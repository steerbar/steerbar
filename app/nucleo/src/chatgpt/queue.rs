//! La cola de mensajes de ChatGPT, la misma en la que escribe su programa de terminal con
//! `codex queue`. ChatGPT la mira cada diez segundos y, cuando la conversación queda libre,
//! empieza un turno con el primero.

use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{env, fs};

use rusqlite::{Connection, OpenFlags, params};
use serde_json::json;

const FILE: &str = "queue_1.sqlite";
const COLUMNS: &str = "id,thread_id,payload_json,queue_order,created_at_ms,updated_at_ms";
const UNKNOWN: &str = "esta versión de ChatGPT guarda los mensajes de otra manera. Escríbeselo allí";

pub struct Queue(PathBuf);

impl Queue {
    pub fn new(home: &Path) -> Self {
        Self(env::var_os("CODEX_SQLITE_HOME").filter(|p| !p.is_empty()).map_or_else(|| home.to_owned(), PathBuf::from))
    }

    /// Deja un mensaje para una conversación. ChatGPT repite `id` al leerlo.
    pub fn add(&self, thread: &str, id: &str, text: &str, now: i64) -> Result<(), String> {
        let payload = json!({ "UserInput": { "content": [{ "type": "text", "text": text, "text_elements": [] }], "client_id": id } });
        let added = self.open()?.execute(
            "INSERT INTO queued_items (id, thread_id, payload_json, queue_order, created_at_ms, updated_at_ms)
             SELECT ?1, ?2, ?3, COALESCE((SELECT MAX(queue_order) FROM queued_items WHERE thread_id = ?2), -1) + 1, ?4, ?4
             WHERE (SELECT COUNT(*) FROM queued_items WHERE thread_id = ?2) < 100",
            params![id, thread, payload.to_string(), now],
        );
        match added.map_err(|e| format!("la cola de ChatGPT no responde ({e})"))? {
            0 => Err("la cola de ChatGPT está llena".into()),
            _ => Ok(()),
        }
    }

    /// Lo retira si ChatGPT no lo ha cogido todavía
    pub fn remove(&self, thread: &str, id: &str) -> bool {
        self.open().is_ok_and(|db| db.execute("DELETE FROM queued_items WHERE thread_id = ?1 AND id = ?2", params![thread, id]).is_ok_and(|n| n > 0))
    }

    /// Solo la abre si es exactamente como la que se conoce: antes no mandar que estropear algo suyo
    fn open(&self) -> Result<Connection, String> {
        let newer = fs::read_dir(&self.0).into_iter().flatten().flatten().any(|f| f.file_name().to_str().is_some_and(|n| n.starts_with("queue_") && n.ends_with(".sqlite") && n != FILE));
        if newer {
            return Err(UNKNOWN.into());
        }
        let db = Connection::open_with_flags(self.0.join(FILE), OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX).map_err(|_| "ChatGPT no tiene cola de mensajes en este ordenador. Escríbeselo allí")?;
        let same = db.busy_timeout(Duration::from_secs(2)).is_ok()
            && db.query_row("SELECT group_concat(name) FROM pragma_table_info('queued_items')", [], |r| r.get::<_, String>(0)).is_ok_and(|names| names == COLUMNS)
            && db.query_row("SELECT 1 FROM sqlite_master WHERE type = 'trigger' AND name = 'queued_items_revision_after_insert'", [], |_| Ok(())).is_ok();
        if same { Ok(db) } else { Err(UNKNOWN.into()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Como la crea Codex 0.180
    const SCHEMA: &str = "CREATE TABLE queued_items (id TEXT PRIMARY KEY NOT NULL, thread_id TEXT NOT NULL, payload_json TEXT NOT NULL,
            queue_order INTEGER NOT NULL CHECK (queue_order >= 0), created_at_ms INTEGER NOT NULL, updated_at_ms INTEGER NOT NULL, UNIQUE (thread_id, queue_order));
        CREATE TABLE queued_thread_revisions (thread_id TEXT PRIMARY KEY NOT NULL, revision INTEGER NOT NULL);
        CREATE TRIGGER queued_items_revision_after_insert AFTER INSERT ON queued_items BEGIN
            INSERT INTO queued_thread_revisions VALUES (NEW.thread_id, 1) ON CONFLICT (thread_id) DO UPDATE SET revision = revision + 1; END;";

    #[test]
    fn deja_los_mensajes_en_orden_y_los_puede_retirar() {
        let dir = env::temp_dir().join(format!("steerbar-cola-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let queue = Queue(dir.clone());
        assert!(queue.add("t1", "a", "hola", 1).is_err(), "no la crea si no está");
        assert!(!dir.join(FILE).exists());

        let db = Connection::open(dir.join(FILE)).unwrap();
        db.execute_batch(SCHEMA).unwrap();
        for (thread, id, text) in [("t1", "a", "¿seguimos?"), ("t2", "b", "otra"), ("t1", "c", "«sí»\ny ya")] {
            assert_eq!(queue.add(thread, id, text, 7), Ok(()));
        }
        let rows = || -> Vec<(String, i64, String)> {
            let mut all = db.prepare("SELECT id, queue_order, payload_json FROM queued_items WHERE thread_id = 't1' ORDER BY queue_order").unwrap();
            all.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?))).unwrap().map(Result::unwrap).collect()
        };
        assert_eq!(rows().iter().map(|r| (&*r.0, r.1)).collect::<Vec<_>>(), [("a", 0), ("c", 1)]);
        let said: serde_json::Value = serde_json::from_str(&rows()[1].2).unwrap();
        assert_eq!((&said["UserInput"]["content"][0]["text"], &said["UserInput"]["client_id"]), (&json!("«sí»\ny ya"), &json!("c")));
        assert_eq!(db.query_row("SELECT revision FROM queued_thread_revisions WHERE thread_id = 't1'", [], |r| r.get::<_, i64>(0)), Ok(2), "ChatGPT se entera");
        assert!(queue.remove("t1", "a") && !queue.remove("t1", "a") && !queue.remove("t2", "c"));
        assert_eq!(rows().len(), 1);

        db.execute_batch("ALTER TABLE queued_items ADD COLUMN algo_nuevo TEXT").unwrap();
        assert_eq!(queue.add("t1", "d", "hola", 8), Err(UNKNOWN.into()), "si ha cambiado, no escribe");
        drop(db); // Windows no borra el archivo mientras SQLite lo mantiene abierto.
        fs::remove_dir_all(dir).unwrap();
    }
}
