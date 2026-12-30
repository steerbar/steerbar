//! Una conexión por perfil mientras se trabaja. Las esperas del servicio nunca paran la lectura
//! de las demás conversaciones. Ni los textos ni las respuestas pasan por la línea de órdenes.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use steerbar_kit::Steerbar;

use crate::live::Live;

fn python(home: &Path) -> Option<PathBuf> {
    let user = std::env::home_dir()?;
    let roots = [home.to_owned(), user.join("AppData/Local/hermes"), user.join(".hermes")];
    let path = if cfg!(windows) { "Scripts/python.exe" } else { "bin/python" };
    let custom = std::env::var_os("STEERBAR_HERMES_DIR").map(PathBuf::from).filter(|path| path.is_absolute());
    custom.into_iter().chain(roots.into_iter().map(|root| root.join("hermes-agent")))
        .filter(|root| root.join("hermes_cli/gateway_client.py").is_file())
        .flat_map(|root| ["venv", ".venv"].map(|env| root.join(env).join(path)))
        .find(|exe| exe.is_file())
}

struct Pipe {
    child: Child,
    ready: bool,
    profile: PathBuf,
    input: SyncSender<Value>,
    output: Receiver<Value>,
}

impl Pipe {
    fn open(home: &Path, profile: &Path) -> Option<Self> {
        let script = std::env::current_exe().ok()?.parent()?.join("gateway.py");
        let mut command = Command::new(python(home)?);
        command.args(["-I", "-B", "-X", "utf8", "-u"]).arg(script)
            .env("HERMES_HOME", profile).env_remove("HERMES_TUI_GATEWAY_URL")
            .env("HERMES_DISABLE_LAZY_INSTALLS", "1")
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0000);
        let mut child = command.spawn().ok()?;
        let (mut writer, reader) = (child.stdin.take()?, child.stdout.take()?);
        let (input, commands) = mpsc::sync_channel::<Value>(128);
        let (events, output) = mpsc::sync_channel(256);
        thread::spawn(move || {
            for command in commands {
                if writeln!(writer, "{command}").and_then(|_| writer.flush()).is_err() {
                    break;
                }
            }
        });
        thread::spawn(move || {
            for line in BufReader::new(reader).lines().map_while(Result::ok) {
                let Ok(event) = serde_json::from_str(&line) else { break };
                if events.send(event).is_err() { break }
            }
        });
        Some(Self { child, input, output, ready: false, profile: profile.to_owned() })
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Pending {
    session: String,
    request: Value,
    shown: bool,
}

// Solo imágenes locales de la caché del propio perfil. Ni rutas de red ni un enlace que
// salga de la caché. Los 5 MB dejan sitio al base64 dentro de la línea de 8 MB.
fn picture(profile: &Path, path: &Path) -> Option<(&'static str, Vec<u8>)> {
    let relative = path.strip_prefix(profile).ok()?;
    if relative.components().any(|part| !matches!(part, std::path::Component::Normal(_))) {
        return None;
    }
    let folder = ["image_cache", "cache/images", "images", "cache/browser"]
        .into_iter().find(|folder| relative.starts_with(folder))?;
    let full = path.canonicalize().ok()?;
    if !full.starts_with(profile.canonicalize().ok()?.join(folder)) || !full.is_file() {
        return None;
    }
    const LIMIT: u64 = 5 * 1024 * 1024;
    let mut bytes = Vec::new();
    std::fs::File::open(full).ok()?.take(LIMIT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() > LIMIT as usize { return None }
    let mime = match bytes.as_slice() {
        [137, 80, 78, 71, 13, 10, 26, 10, ..] => "image/png",
        [255, 216, 255, ..] => "image/jpeg",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        _ => return None,
    };
    Some((mime, bytes))
}

#[derive(Default)]
pub struct Bridge {
    pipe: Option<Pipe>,
    retry: Option<Instant>,
    used: Option<Instant>,
    watching: HashSet<String>,
    sending: HashMap<String, (String, Instant)>,
    asks: HashMap<String, Pending>,
    pub live: HashMap<String, Live>,
}

pub fn refused(app: &mut Steerbar, session: &str, id: &str, uncertain: bool) {
    let reason = match (app.language().as_str(), uncertain) {
        ("en", true) => "Hermes didn't confirm delivery. Check the chat before sending again.",
        ("en", false) => "Open this profile in Hermes and try again in a local chat.",
        (_, true) => "Hermes no ha confirmado la entrega. Comprueba el chat antes de volver a enviar.",
        (_, false) => "Abre este perfil en Hermes y vuelve a intentarlo en un chat local.",
    };
    app.result(session, id, "refused", reason);
}

impl Bridge {
    fn start(&mut self, home: &Path, profile: &Path) -> bool {
        self.used = Some(Instant::now());
        if self.pipe.is_none() {
            self.pipe = Pipe::open(home, profile);
            self.retry = Some(Instant::now() + Duration::from_secs(12));
        }
        self.pipe.is_some()
    }

    fn post(&self, value: Value) -> bool {
        self.pipe.as_ref().is_some_and(|p| p.input.try_send(value).is_ok())
    }

    pub fn send(&mut self, home: &Path, profile: &Path, session: &str, id: &str, text: &str) -> bool {
        if self.sending.contains_key(id) { return true }
        if self.start(home, profile) && self.post(json!({"type":"send", "id":id, "session":session, "text":text})) {
            self.sending.insert(id.into(), (session.into(), Instant::now()));
            return true;
        }
        false
    }

    pub fn answer(&self, session: &str, id: &str, answer: Value) {
        if self.asks.get(id).is_some_and(|ask| ask.shown && ask.session == session) {
            self.post(json!({"type":"answer","session":session,"id":id,"answer":answer}));
        }
    }

    pub fn active(&self) -> bool {
        self.pipe.is_some()
    }

    pub fn follow(&mut self, home: &Path, profile: &Path, working: HashSet<String>) {
        if !working.is_empty() && (self.pipe.is_some() || self.retry.is_none_or(|t| t <= Instant::now()))
            && self.start(home, profile) {
            for sid in working.difference(&self.watching) {
                // Al engancharnos a un turno que empezó en Hermes ya pasó su primer evento.
                self.live.remove(sid);
                self.post(json!({"type":"watch","session":sid}));
            }
        }
        for sid in self.watching.difference(&working) {
            self.post(json!({"type":"forget","session":sid}));
        }
        if self.pipe.is_some() {
            self.watching = working;
        }
        if self.watching.is_empty() && self.sending.is_empty() && self.asks.is_empty()
            && self.used.is_some_and(|t| t.elapsed() > Duration::from_secs(15)) {
            self.pipe = None;
        }
    }

    pub fn show(&mut self, app: &mut Steerbar, name: &str, sessions: &HashSet<String>) {
        for (id, ask) in &mut self.asks {
            let session = format!("{name}:{}", ask.session);
            if !ask.shown && sessions.contains(&session) {
                app.ask(&session, id, ask.request.clone());
                ask.shown = true;
            }
        }
    }

    pub fn waiting(&self, sid: &str) -> Option<&'static str> {
        let ask = self.asks.values().find(|ask| ask.session == sid)?;
        Some(if ask.request["kind"] == "question" { "input needed" } else { "permission prompt" })
    }

    pub fn poll(&mut self, app: &mut Steerbar, name: &str) {
        while let Some(pipe) = &self.pipe {
            match pipe.output.try_recv() {
                Ok(event) => self.hear(app, name, event),
                Err(mpsc::TryRecvError::Disconnected) => return self.stop(app, name),
                Err(mpsc::TryRecvError::Empty) => break,
            }
        }
        if self.sending.values().any(|(_, at)| at.elapsed() > Duration::from_secs(30)) {
            self.stop(app, name);
        }
    }

    fn hear(&mut self, app: &mut Steerbar, name: &str, event: Value) {
        let id = event["id"].as_str().unwrap_or_default();
        let Some(sid) = event["session"].as_str() else { return };
        let session = format!("{name}:{sid}");
        match event["type"].as_str().unwrap_or_default() {
            "ready" => {
                if let Some(pipe) = &mut self.pipe { pipe.ready = true }
            }
            "image" => {
                if let Some(pipe) = &self.pipe && let Some(path) = event["path"].as_str()
                    && let Some((mime, bytes)) = picture(&pipe.profile, Path::new(path)) {
                    app.image(&session, id, mime, event["tool"].as_str().unwrap_or_default(), &bytes);
                }
            }
            "result" => {
                let Some((wanted, _)) = self.sending.remove(id) else { return };
                if event["ok"] == true && !sid.is_empty() && (wanted.is_empty() || wanted == sid) {
                    app.result(&session, id, "delivered", "");
                    self.watching.insert(sid.to_string());
                } else {
                    refused(app, &format!("{name}:{wanted}"), id, true);
                }
            }
            "ask" => {
                self.asks.entry(id.to_string()).or_insert_with(|| Pending {
                    session: sid.into(), request: event["request"].clone(), shown: false,
                });
            }
            "closed" => {
                if self.asks.get(id).is_some_and(|ask| ask.session == sid)
                    && self.asks.remove(id).is_some_and(|ask| ask.shown) {
                    app.closed(id, event["here"] == true);
                }
            }
            kind => self.live.entry(sid.into()).or_default().hear(kind, &event),
        }
    }

    pub fn stop(&mut self, app: &mut Steerbar, name: &str) {
        let connected = self.pipe.as_ref().is_some_and(|p| p.ready);
        self.pipe = None;
        for (id, (sid, _)) in self.sending.drain() {
            refused(app, &format!("{name}:{sid}"), &id, connected);
        }
        for (id, ask) in self.asks.drain() {
            if ask.shown { app.closed(&id, false) }
        }
        self.watching.clear();
        self.live.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn una_herramienta_no_puede_ensenar_un_archivo_fuera_de_la_cache_del_perfil() {
        let home = std::env::temp_dir().join(format!("hermes-imagen-{}-{}", std::process::id(), crate::now()));
        fs::create_dir_all(home.join("cache/images")).unwrap();
        let image = home.join("cache/images/foto.png");
        let other = home.join("otra.png");
        fs::write(&image, b"\x89PNG\r\n\x1a\n").unwrap();
        fs::copy(&image, &other).unwrap();
        assert_eq!(picture(&home, &image).unwrap().0, "image/png");
        assert!(picture(&home, &other).is_none());
        assert!(picture(&home, &home.join("cache/images/../../otra.png")).is_none());
        fs::write(&image, b"texto").unwrap();
        assert!(picture(&home, &image).is_none());
        fs::remove_dir_all(home).unwrap();
    }
}
