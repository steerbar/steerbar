//! La base de datos de un perfil: qué conversaciones están en marcha y qué se ha dicho en ellas

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OpenFlags, Row, params};
use serde_json::Value;

use crate::story::{self, Line};

/// Las que llevan más tiempo quietas no se enseñan
const RECENT: f64 = 12.0 * 3600.0;
const MAX_SESSIONS: usize = 40;
/// Mensajes que se leen de cada una. Un turno larguísimo se cuenta por su final.
const MAX_LINES: usize = 80;

/// Algo que cambia cada vez que alguien escribe en la base, sin abrirla. El principio de `-shm` lleva
/// la cuenta de los cambios; mirar la hora de los archivos no basta, porque Hermes los tiene abiertos.
pub fn stamp(path: &Path) -> Vec<u8> {
    let mut stamp = Vec::with_capacity(64);
    if let Ok(meta) = fs::metadata(path) {
        let changed = meta.modified().ok().and_then(|at| at.duration_since(UNIX_EPOCH).ok()).unwrap_or_default();
        stamp.extend(meta.len().to_le_bytes());
        stamp.extend(changed.as_nanos().to_le_bytes());
    }
    let mut shm = path.as_os_str().to_owned();
    shm.push("-shm");
    if let Ok(file) = File::open(shm) {
        let _ = file.take(48).read_to_end(&mut stamp);
    }
    stamp
}

pub struct Base(Connection);

pub struct Conversation {
    pub id: String,
    pub local: bool,
    pub state: Value,
    pub said: String,
}

pub struct Session {
    pub id: String,
    pub owner: String,
    pub local: bool,
    pub title: String,
    pub model: String,
    pub cwd: String,
    pub last: f64,
    /// Hasta cuándo tiene reservado el turno, si está en marcha
    pub lease: Option<f64>,
}

/// Un número, aunque la columna lo guarde como texto
fn number(row: &Row, at: usize) -> f64 {
    match row.get_ref(at) {
        Ok(ValueRef::Integer(n)) => n as f64,
        Ok(ValueRef::Real(n)) => n,
        Ok(ValueRef::Text(text)) => std::str::from_utf8(text).ok().and_then(|text| text.parse().ok()).unwrap_or_default(),
        _ => 0.0,
    }
}

fn text(row: &Row, at: usize) -> String {
    match row.get_ref(at) {
        Ok(ValueRef::Text(text)) => String::from_utf8_lossy(text).into_owned(),
        _ => String::new(),
    }
}

impl Base {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
        db.busy_timeout(Duration::from_millis(200))?;
        Ok(Self(db))
    }

    /// Las columnas de una tabla. Cada versión de Hermes tiene las suyas: lo que falte se deja en blanco.
    fn columns(&self, table: &str) -> rusqlite::Result<impl Fn(&str) -> String + use<>> {
        let names = self.0.prepare(&format!("PRAGMA table_info({table})"))?.query_map([], |row| row.get(1))?.collect::<Result<Vec<String>, _>>()?;
        Ok(move |name: &str| if names.iter().any(|known| known == name) { name.to_owned() } else { "NULL".to_owned() })
    }

    /// Las conversaciones que hay que enseñar, y hasta cuándo vale la respuesta si no cambia nada
    pub fn open_sessions(&self, now: f64) -> rusqlite::Result<(Vec<Conversation>, f64)> {
        let leases = self.leases(now)?;
        let until = leases.values().copied().fold(f64::INFINITY, f64::min);
        let all = self.sessions(&leases, now)?;
        // Al comprimir, la fila nueva guarda los mensajes, pero el servicio sigue dirigiendo la original.
        let mut seen = HashSet::new();
        let told = all.iter().filter(|s| seen.insert(&s.owner)).map(|session| {
            let lines = self.lines(&session.id)?;
            let (state, said) = story::tell(session, &lines);
            Ok(Conversation { id: session.owner.clone(), local: session.local, state, said })
        });
        Ok((told.collect::<rusqlite::Result<_>>()?, until))
    }

    /// Los turnos en marcha
    fn leases(&self, now: f64) -> rusqlite::Result<HashMap<String, f64>> {
        let mut live = HashMap::new();
        let leases = self.columns("session_turn_leases")?;
        if leases("conversation_id") != "NULL" && leases("expires_at") != "NULL" {
            let mut query = self.0.prepare("SELECT conversation_id, expires_at FROM session_turn_leases WHERE expires_at > ?")?;
            for row in query.query_map([now], |row| Ok((text(row, 0), number(row, 1))))? {
                let (id, until) = row?;
                live.insert(id, until);
            }
        }
        // El servicio anota el turno antes de reservarlo. En la cola aún no está trabajando.
        let admissions = self.columns("session_admissions")?;
        if admissions("target_session_id") != "NULL" && admissions("status") != "NULL" {
            let mut query = self.0.prepare("SELECT DISTINCT target_session_id FROM session_admissions WHERE status = 'started'")?;
            for id in query.query_map([], |row| Ok(text(row, 0)))? {
                live.entry(id?).or_insert(now + 60.0);
            }
        }
        Ok(live)
    }

    fn sessions(&self, leases: &HashMap<String, f64>, now: f64) -> rusqlite::Result<Vec<Session>> {
        let c = self.columns("sessions")?;
        let (last, started) = (c("last_activity_at"), c("started_at"));
        let sql = format!(
            "SELECT id, {title}, {model}, {cwd}, COALESCE({last}, {started}, 0) AS last, {ended}, {pinned}, {source}, {chat} FROM sessions
             WHERE COALESCE({hidden}, 0) = 0 AND COALESCE({archived}, 0) = 0 AND COALESCE({source}, '') <> 'cron'
               AND (COALESCE({pinned}, 0) <> 0 OR CAST(COALESCE({last}, {started}, 0) AS REAL) > ?1 OR id IN (SELECT value FROM json_each(?2)) OR {chat} IN (SELECT value FROM json_each(?2)))
             ORDER BY last DESC LIMIT ?3",
            title = c("title"), model = c("model"), cwd = c("cwd"), ended = c("ended_at"), pinned = c("pinned"), hidden = c("hidden"), archived = c("archived"), source = c("source"), chat = c("chat_id"),
        );
        let live = Value::from(leases.keys().cloned().collect::<Vec<_>>()).to_string();
        let mut query = self.0.prepare(&sql)?;
        let all = query.query_map(params![now - RECENT, live, MAX_SESSIONS as i64], |row| {
            let id = text(row, 0);
            let (ended, pinned) = (number(row, 5), number(row, 6) != 0.0);
            let (source, chat) = (text(row, 7), text(row, 8));
            let local = matches!(source.as_str(), "desktop" | "local" | "gui" | "cli" | "tui" | "acp" | "oneshot" | "tool");
            let owner = if local && chat.starts_with("local-") { chat } else { id.clone() };
            let lease = leases.get(&owner).or_else(|| leases.get(&id)).copied();
            // Una terminada deja de salir, menos si está fijada o la han retomado
            let shown = pinned || lease.is_some() || ended == 0.0 || ended > now;
            Ok(shown.then(|| Session { id, owner, local, title: text(row, 1), model: text(row, 2), cwd: text(row, 3), last: number(row, 4), lease }))
        })?;
        all.filter_map(Result::transpose).collect()
    }

    /// Lo último que se ha dicho en una conversación, de lo más viejo a lo más nuevo
    fn lines(&self, session: &str) -> rusqlite::Result<Vec<Line>> {
        let c = self.columns("messages")?;
        let sql = format!(
            "SELECT id, role, content, tool_calls, tool_call_id, timestamp, {kind}, {finish} FROM messages
             WHERE session_id = ?1 AND COALESCE({active}, 1) <> 0 AND COALESCE({compacted}, 0) = 0 ORDER BY id DESC LIMIT ?2",
            kind = c("display_kind"), finish = c("finish_reason"), active = c("active"), compacted = c("compacted"),
        );
        let mut query = self.0.prepare(&sql)?;
        let read = |row: &Row| {
            Ok(Line { id: row.get(0)?, role: text(row, 1), content: text(row, 2), calls: text(row, 3), call: text(row, 4), at: (number(row, 5) * 1000.0) as i64, kind: text(row, 6), finish: text(row, 7) })
        };
        let mut lines = query.query_map(params![session, MAX_LINES as i64], read)?.collect::<rusqlite::Result<Vec<_>>>()?;
        // En un turno muy largo, el mensaje que lo empezó se ha quedado fuera
        if lines.len() == MAX_LINES && !lines.iter().any(Line::starts) {
            let sql = sql.replace("ORDER BY", "AND role = 'user' ORDER BY");
            let asked = self.0.prepare(&sql)?.query_map(params![session, 10], read)?.collect::<rusqlite::Result<Vec<_>>>()?;
            lines.extend(asked.into_iter().find(Line::starts));
        }
        lines.reverse();
        Ok(lines)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub const NOW: f64 = 1_800_000_000.0;

    pub fn base() -> Base {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE sessions(id TEXT PRIMARY KEY, title TEXT, model TEXT, last_activity_at REAL, pinned INTEGER, archived INTEGER, hidden INTEGER, ended_at REAL, source TEXT, cwd TEXT, started_at REAL);
             CREATE TABLE messages(id INTEGER PRIMARY KEY, session_id TEXT, role TEXT, content TEXT, tool_name TEXT, tool_calls TEXT, tool_call_id TEXT, timestamp REAL, active INTEGER, compacted INTEGER, display_kind TEXT, finish_reason TEXT);
             CREATE TABLE session_turn_leases(conversation_id TEXT PRIMARY KEY, expires_at REAL);",
        ).unwrap();
        Base(db)
    }

    impl Base {
        pub fn session(&self, id: &str, last: f64, more: &str) {
            self.0.execute("INSERT INTO sessions VALUES(?1, 'Título', 'opus', ?2, 0, 0, 0, NULL, 'desktop', '/home/yo/juego', ?2)", params![id, last]).unwrap();
            if !more.is_empty() {
                self.0.execute(&format!("UPDATE sessions SET {more} WHERE id = ?1"), [id]).unwrap();
            }
        }

        pub fn lease(&self, id: &str, until: f64) {
            self.0.execute("INSERT OR REPLACE INTO session_turn_leases VALUES(?1, ?2)", params![id, until]).unwrap();
        }

        pub fn say(&self, session: &str, at: f64, role: &str, content: &str, more: &str) {
            self.0.execute("INSERT INTO messages(session_id, role, content, timestamp, active, compacted) VALUES(?1, ?2, ?3, ?4, 1, 0)", params![session, role, content, at]).unwrap();
            if !more.is_empty() {
                self.0.execute(&format!("UPDATE messages SET {more} WHERE id = last_insert_rowid()"), []).unwrap();
            }
        }

        fn ids(&self) -> Vec<String> {
            self.open_sessions(NOW).unwrap().0.into_iter().map(|s| s.id).collect()
        }
    }

    #[test]
    fn salen_las_recientes_las_fijadas_y_las_que_trabajan() {
        let base = base();
        base.session("reciente", NOW - 60.0, "");
        base.session("vieja", NOW - RECENT * 2.0, "");
        base.session("fijada", NOW - RECENT * 3.0, "pinned = 1");
        base.session("en-marcha", NOW - RECENT * 4.0, "");
        base.lease("en-marcha", NOW + 30.0);
        base.session("oculta", NOW, "hidden = 1");
        base.session("archivada", NOW, "archived = 1");
        base.session("programada", NOW, "source = 'cron'");
        base.session("terminada", NOW - 5.0, "ended_at = 1799999999");
        assert_eq!(base.ids(), ["reciente", "fijada", "en-marcha"]);
    }

    #[test]
    fn los_canales_de_mensajeria_se_ven_pero_no_reciben_texto_del_plugin() {
        let db = base();
        for source in ["gui", "desktop", "local", "cli", "acp", "telegram", ""] {
            db.session(source, NOW, &format!("source = '{source}'"));
        }
        let (open, _) = db.open_sessions(NOW).unwrap();
        assert_eq!(open.len(), 7);
        for chat in open {
            assert_eq!(chat.local, !matches!(chat.id.as_str(), "telegram" | ""));
        }
    }

    #[test]
    fn el_servicio_puede_empezar_sin_reserva_y_la_continuacion_conserva_el_destino() {
        let db = base();
        db.session("local-uno", NOW - 60.0, "ended_at = 1799999990");
        db.session("tramo", NOW, "");
        db.0.execute_batch("ALTER TABLE sessions ADD COLUMN chat_id TEXT;
            UPDATE sessions SET chat_id = 'local-uno', source = 'local';
            CREATE TABLE session_admissions(target_session_id TEXT, status TEXT);
            INSERT INTO session_admissions VALUES('local-uno','started');").unwrap();
        db.say("tramo", NOW, "user", "Sigue", "");
        let (open, _) = db.open_sessions(NOW).unwrap();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].id, "local-uno");
        assert_eq!(open[0].state["status"], "busy");
        assert_eq!(open[0].state["turn"]["id"], "1");
        db.0.execute_batch("UPDATE session_admissions SET status='terminal'").unwrap();
        assert_eq!(db.open_sessions(NOW).unwrap().0[0].state["status"], "idle");
    }

    #[test]
    fn un_turno_acaba_tambien_porque_pasa_su_hora() {
        let base = base();
        base.session("s1", NOW, "");
        base.lease("s1", NOW + 30.0);
        base.lease("otra", NOW - 1.0);
        let (open, until) = base.open_sessions(NOW).unwrap();
        assert_eq!((&open[0].state["status"], until), (&"busy".into(), NOW + 30.0));
        assert_eq!(base.open_sessions(NOW + 31.0).unwrap().0[0].state["status"], "idle");
    }

    #[test]
    fn una_version_de_hermes_con_menos_columnas_tambien_vale() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch(
            "CREATE TABLE sessions(id TEXT PRIMARY KEY, source TEXT, model TEXT, started_at REAL, ended_at REAL, title TEXT);
             CREATE TABLE messages(id INTEGER PRIMARY KEY, session_id TEXT, role TEXT, content TEXT, tool_calls TEXT, tool_call_id TEXT, timestamp REAL);
             INSERT INTO sessions VALUES('s1', 'cli', 'opus', 1799999000, NULL, 'Antigua');
             INSERT INTO messages VALUES(1, 's1', 'user', 'Hola', NULL, NULL, 1799999001);",
        ).unwrap();
        let (open, _) = Base(db).open_sessions(NOW).unwrap();
        assert_eq!(open[0].state["name"], "Antigua");
    }

    #[test]
    fn si_no_se_puede_leer_no_parece_vacia() {
        assert!(Base(Connection::open_in_memory().unwrap()).open_sessions(NOW).is_err());
    }

    #[test]
    fn de_un_turno_larguisimo_se_recuerda_cuando_empezo() {
        let base = base();
        base.session("s1", NOW, "");
        base.lease("s1", NOW + 30.0);
        base.say("s1", NOW - 900.0, "user", "Hazlo", "");
        for n in 0..MAX_LINES + 20 {
            base.say("s1", NOW - 800.0 + n as f64, "assistant", "sigo", "");
        }
        let (open, _) = base.open_sessions(NOW).unwrap();
        assert_eq!(open[0].state["turn"]["at"], (NOW as i64 - 900) * 1000);
    }

    #[test]
    fn se_nota_cada_cambio_sin_abrir_la_base() {
        let folder = std::env::temp_dir().join(format!("steerbar-hermes-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("state.db");
        let db = Connection::open(&path).unwrap();
        db.pragma_update(None, "journal_mode", "wal").unwrap();
        db.execute_batch("CREATE TABLE a(b)").unwrap();
        let mut last = stamp(&path);
        assert_eq!(stamp(&path), last);
        for _ in 0..3 {
            db.execute("INSERT INTO a VALUES(1)", []).unwrap();
            let new = stamp(&path);
            assert_ne!(new, last);
            last = new;
        }
        // También cuando empieza a escribir otra vez sobre lo mismo
        db.pragma_query(None, "wal_checkpoint", |_| Ok(())).unwrap();
        last = stamp(&path);
        db.execute("INSERT INTO a VALUES(2)", []).unwrap();
        assert_ne!(stamp(&path), last);
        drop(db);
        fs::remove_dir_all(folder).unwrap();
    }
}
