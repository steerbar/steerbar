//! La carpeta de las notas. Cada una es un archivo `.md`, y su nombre es también cómo se la llama desde la tarjeta.
//!
//! Aquí puede escribir más gente: la persona con otro programa, o la nube que tenga puesta. Por eso no se pisa nada
//! sin mirar antes, y un nombre que no puso esto no se toca.

use std::collections::HashMap;
use std::fs::{self, File, Metadata};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, ErrorKind, Write};
use std::path::{Component, Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime};

use base64::prelude::*;
use serde_json::{Value, json};

use crate::system;
use crate::words::{file_name, gist, is_blank, is_reserved};

const MOST: u64 = 2 * 1024 * 1024;
const MOST_PICTURE: u64 = 5 * 1024 * 1024;
const PICTURES: [(&str, &str); 4] = [("image/png", "png"), ("image/jpeg", "jpg"), ("image/gif", "gif"), ("image/webp", "webp")];
/// En español y en inglés: si cambia el idioma, la carpeta y lo que hay en ella siguen siendo las mismas
const HOMES: [&str; 2] = ["Notas de Steerbar", "Steerbar notes"];
const ALBUMS: [&str; 2] = ["imagenes", "images"];
const UNTITLED: [&str; 2] = ["Nota", "Note"];

pub struct Shelf {
    /// Donde el plugin guarda lo suyo. Un `carpeta.txt` ahí dice qué otra carpeta usar.
    data: PathBuf,
    documents: Option<PathBuf>,
    pub spanish: bool,
    /// Lo que se leyó de cada una, y de cuándo era: solo se vuelve a leer la que cambia
    seen: HashMap<String, (Stamp, Gist)>,
    /// Las que se están escribiendo
    open: HashMap<String, Open>,
}

type Stamp = (SystemTime, u64);

#[derive(Clone)]
struct Gist {
    title: String,
    note: String,
    version: String,
}

/// Lo que se recuerda de una mientras se escribe en ella
#[derive(Clone, Default)]
struct Open {
    /// El archivo se llama como su título, así que cambia con él
    follows: bool,
    /// El título que tenía la última vez. Cuando se repite es que ya no se está escribiendo.
    title: String,
    /// Lo último que se ha escrito desde aquí
    wrote: Option<String>,
}

/// Un archivo de texto y cómo está escrito, para dejarlo igual
struct Paper {
    text: String,
    mark: bool,
    crlf: bool,
    version: String,
}

impl Paper {
    /// `None` si no es una nota: mide demasiado o no es texto
    fn read(path: &Path) -> io::Result<Option<Self>> {
        if fs::metadata(path)?.len() > MOST { Ok(None) } else { fs::read(path).map(Self::from) }
    }

    /// Lo que no es UTF-8 no se toca: al guardarlo se perdería algo
    fn from(bytes: Vec<u8>) -> Option<Self> {
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        let version = format!("{:x}-{:x}", bytes.len(), hasher.finish());
        let whole = String::from_utf8(bytes).ok()?;
        let (mark, text) = whole.strip_prefix('\u{feff}').map_or((false, whole.as_str()), |text| (true, text));
        Some(Self { mark, crlf: text.contains("\r\n"), version, text: text.replace("\r\n", "\n") })
    }

    fn bytes(&self) -> Vec<u8> {
        let text = if self.crlf { self.text.replace('\n', "\r\n") } else { self.text.clone() };
        [if self.mark { "\u{feff}" } else { "" }, &text].concat().into_bytes()
    }
}

/// La lista, para la tarjeta
pub struct List {
    pub folder: String,
    pub pages: Value,
}

impl Shelf {
    pub fn new(data: PathBuf, documents: Option<PathBuf>) -> Self {
        Self { data, documents, spanish: true, seen: HashMap::new(), open: HashMap::new() }
    }

    fn say(&self, es: &str, en: &str) -> String {
        if self.spanish { es } else { en }.to_owned()
    }

    /// De los dos nombres, el que ya haya. Si no hay ninguno, el del idioma de la tarjeta.
    fn named(&self, place: &Path, [es, en]: [&str; 2]) -> PathBuf {
        let (first, second) = if self.spanish { (es, en) } else { (en, es) };
        let other = place.join(second);
        if other.is_dir() && !place.join(first).is_dir() { other } else { place.join(first) }
    }

    fn folder(&self) -> Result<PathBuf, String> {
        let chosen = fs::read_to_string(self.data.join("carpeta.txt")).unwrap_or_default();
        let chosen = chosen.trim_start_matches('\u{feff}').lines().next().unwrap_or_default().trim().trim_matches('"');
        if !chosen.is_empty() {
            return Ok(self.data.join(chosen));
        }
        let documents = self.documents.as_deref().ok_or_else(|| self.say("No encuentro tu carpeta de Documentos", "Couldn’t find your Documents folder"))?;
        Ok(self.named(documents, HOMES))
    }

    /// Dónde está esa nota. Solo vale el nombre de un archivo de la carpeta, sin salirse de ella.
    fn path(&self, id: &str) -> Result<PathBuf, String> {
        let mut parts = Path::new(id).components();
        let alone = matches!((parts.next(), parts.next()), (Some(Component::Normal(_)), None));
        if !alone || !is_note(id) || id.contains([':', '/', '\\']) || is_reserved(id) {
            return Err(self.gone());
        }
        Ok(self.folder()?.join(id))
    }

    fn gone(&self) -> String {
        self.say("Esta nota ya no está en su carpeta", "This note is no longer in its folder")
    }

    /* ---------- La lista ---------- */

    /// Las que hay, con la última que se ha tocado la primera
    pub fn list(&mut self) -> List {
        let folder = self.folder().unwrap_or_default();
        let (mut all, mut seen) = (Vec::new(), HashMap::new());
        for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
            let (Ok(name), Ok(meta)) = (entry.file_name().into_string(), entry.metadata()) else { continue };
            let Ok(at) = meta.modified() else { continue };
            if !meta.is_file() || !is_note(&name) {
                continue;
            }
            let stamp = (at, meta.len());
            let gist = match self.seen.remove(&name) {
                Some((before, gist)) if before == stamp => gist,
                _ => glance(&entry.path(), &meta),
            };
            all.push((at, name.clone(), gist.clone()));
            seen.insert(name, (stamp, gist));
        }
        self.seen = seen;
        all.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let pages = all.into_iter().map(|(at, id, Gist { title, note, version })| {
            let title = if title.is_empty() { stem(&id).to_owned() } else { title };
            json!({ "id": id, "title": title, "note": note, "at": millis(at), "version": version })
        });
        // Hasta que no hay ninguna, tampoco hay carpeta que abrir
        List { pages: pages.collect(), folder: if folder.is_dir() { folder.to_string_lossy().into_owned() } else { String::new() } }
    }

    /* ---------- Una nota ---------- */

    /// Hace lo que se pide de una y dice qué contestar
    pub fn answer(&mut self, order: &Value) -> Result<Value, String> {
        let of = |name: &str| order[name].as_str().unwrap_or_default();
        let page = of("page");
        match of("do") {
            "open" => self.open(page),
            "save" => self.save(page, of("text"), of("version")),
            "close" => self.close(page).map(|()| json!({})),
            "delete" => self.delete(page).map(|()| json!({})),
            "attach" => self.attach(of("mime"), of("data")),
            "picture" => self.picture(of("src")),
            _ => Err(self.say("Esta versión de las notas no sabe hacer eso", "This version of Notes can’t do that")),
        }
    }

    /// Como la espera la tarjeta. Lleva el texto solo si se pide abrirla.
    fn page(&self, id: &str, paper: &Paper, whole: bool) -> Value {
        let at = self.path(id).ok().and_then(|path| fs::metadata(path).ok()?.modified().ok()).map_or(0, millis);
        let mut page = json!({ "id": id, "title": gist(&paper.text).0, "version": paper.version, "at": at });
        if whole {
            page["text"] = paper.text.clone().into();
        }
        page
    }

    fn open(&mut self, id: &str) -> Result<Value, String> {
        let failed = |e: io::Error| if e.kind() == ErrorKind::NotFound { self.gone() } else { format!("{}{e}", self.say("No se ha podido abrir. ", "Couldn’t open it. ")) };
        let odd = || self.say("Este archivo no se puede abrir aquí: es demasiado largo o no es texto", "This file can’t be opened here: it’s too long or it isn’t text");
        let paper = Paper::read(&self.path(id)?).map_err(failed)?.ok_or_else(odd)?;
        let title = gist(&paper.text).0;
        // Si ya se estaba escribiendo, puede que su nombre vaya por detrás del título
        let follows = self.open.get(id).is_some_and(|open| open.follows) || UNTITLED.iter().any(|none| is_name(stem(id), &file_name(&title, none)));
        self.open.insert(id.to_owned(), Open { follows, title, wrote: None });
        Ok(json!({ "page": self.page(id, &paper, true) }))
    }

    fn save(&mut self, id: &str, text: &str, version: &str) -> Result<Value, String> {
        let failed = |spanish: bool, e: &io::Error| format!("{}{e}", if spanish { "No se ha podido guardar. " } else { "Couldn’t save it. " });
        let spanish = self.spanish;
        let folder = self.folder()?;
        fs::create_dir_all(&folder).map_err(|e| failed(spanish, &e))?;
        let title = gist(text).0;
        let mut paper = Paper { text: text.replace("\r\n", "\n"), mark: false, crlf: false, version: String::new() };
        let mut open = self.open.get(id).cloned().unwrap_or_default();
        let (mut id, mut notice, mut same) = (id.to_owned(), None, false);
        if id.is_empty() {
            id = free(&folder, &file_name(&title, &self.say(UNTITLED[0], UNTITLED[1])), "");
            open = Open { follows: true, ..Open::default() };
        } else {
            let path = self.path(&id)?;
            // La que ya no está se vuelve a hacer: lo escrito vale más que haberla borrado
            if path.exists() {
                let there = Paper::read(&path).map_err(|e| failed(spanish, &e))?;
                same = there.as_ref().is_some_and(|there| there.text == paper.text);
                let known = there.as_ref().is_some_and(|there| there.version == version || Some(&there.version) == open.wrote.as_ref());
                (paper.mark, paper.crlf) = there.map_or((false, false), |there| (there.mark, there.crlf));
                if !same && !known {
                    let name = format!("{} ({})", stem(&id), self.say("otra copia", "another copy"));
                    self.open.remove(&id);
                    id = free(&folder, &name, "");
                    open = Open::default();
                    notice = Some(self.say("Esta nota ha cambiado en otro programa mientras escribías. Se quedan las dos: ahora estás en una copia.", "This note changed in another program while you were writing. Both are kept: you’re now in a copy."));
                }
            }
        }
        let bytes = paper.bytes();
        if !same {
            write(&folder.join(&id), &bytes).map_err(|e| failed(spanish, &e))?;
        }
        paper.version = Paper::from(bytes).map(|paper| paper.version).unwrap_or_default();
        open.wrote = Some(paper.version.clone());
        // Mientras se escribe el título, el archivo no va cambiando de nombre con cada letra
        let settled = open.title == title;
        open.title = title;
        self.open.insert(id.clone(), open);
        if settled {
            id = self.rename(&folder, id);
        }
        let mut answer = json!({ "page": self.page(&id, &paper, false) });
        if let Some(notice) = notice {
            answer["notice"] = notice.into();
        }
        Ok(answer)
    }

    /// Le pone el nombre de su título, si es lo que llevaba. Si no se puede, se queda como estaba.
    fn rename(&mut self, folder: &Path, id: String) -> String {
        let Some(open) = self.open.get(&id).filter(|open| open.follows) else { return id };
        let name = file_name(&open.title, &self.say(UNTITLED[0], UNTITLED[1]));
        if is_name(stem(&id), &name) {
            return id;
        }
        let next = free(folder, &name, &id);
        if fs::rename(folder.join(&id), folder.join(&next)).is_err() {
            return id;
        }
        if let Some(open) = self.open.remove(&id) {
            self.open.insert(next.clone(), open);
        }
        next
    }

    /// Ya no se escribe en ella
    fn close(&mut self, id: &str) -> Result<(), String> {
        let Some(open) = self.open.get(id).filter(|open| open.wrote.is_some()) else {
            self.open.remove(id);
            return Ok(());
        };
        let (path, wrote) = (self.path(id)?, open.wrote.clone());
        // Si se ha dejado sin nada, sobra, y no hay nada que recuperar de la Papelera. Lo que haya escrito otro programa
        // no se toca.
        let empty = matches!(Paper::read(&path), Ok(Some(paper)) if Some(&paper.version) == wrote.as_ref() && is_blank(&paper.text));
        if empty {
            let _ = fs::remove_file(&path);
        }
        let last = if empty { id.to_owned() } else { self.rename(&self.folder()?, id.to_owned()) };
        self.open.remove(&last);
        Ok(())
    }

    fn delete(&mut self, id: &str) -> Result<(), String> {
        let path = self.path(id)?;
        if path.exists() && !system::throw(&path) {
            return Err(self.say("No se ha podido llevar a la Papelera. Puede que la esté usando otro programa.", "Couldn’t move it to the Recycle Bin. Another program may be using it."));
        }
        self.open.remove(id);
        Ok(())
    }

    /* ---------- Las imágenes ---------- */

    /// La guarda al lado de las notas y dice cómo se la nombra en el texto
    fn attach(&self, mime: &str, data: &str) -> Result<Value, String> {
        let failed = |why: String| self.say("No se ha podido guardar la imagen. ", "Couldn’t save the picture. ") + &why;
        let bytes = BASE64_STANDARD.decode(data).map_err(|e| failed(e.to_string()))?;
        let (_, end) = PICTURES.iter().find(|(kind, _)| *kind == mime && kind_of(&bytes) == Some(mime)).ok_or_else(|| self.say("Esa imagen no es de las que se pueden poner", "That kind of picture can’t be added"))?;
        let album = self.named(&self.folder()?, ALBUMS);
        fs::create_dir_all(&album).map_err(|e| failed(e.to_string()))?;
        let [year, month, day, hour, minute, second] = system::clock();
        for n in 1.. {
            let more = if n > 1 { format!("-{n}") } else { String::new() };
            let name = format!("{year}{month:02}{day:02}-{hour:02}{minute:02}{second:02}{more}.{end}");
            match File::create_new(album.join(&name)).and_then(|mut file| file.write_all(&bytes)) {
                Ok(()) => return Ok(json!({ "src": format!("{}/{name}", stem_of(&album)) })),
                Err(e) if e.kind() == ErrorKind::AlreadyExists && n < 1000 => {}
                Err(e) => return Err(failed(e.to_string())),
            }
        }
        unreachable!("acaba antes")
    }

    /// Una de las que nombra una nota. Solo de dentro de la carpeta: lo que pone en una nota puede venir de cualquiera, y
    /// una dirección de red haría que Windows se presentara allí con el nombre de la persona.
    fn picture(&self, src: &str) -> Result<Value, String> {
        let lost = || self.say("No encuentro esa imagen", "Couldn’t find that picture");
        let src = decode(src);
        let inside = !src.contains(':') && Path::new(&src).components().all(|part| match part {
            Component::Normal(name) => !is_reserved(&name.to_string_lossy()),
            Component::CurDir => true,
            _ => false,
        });
        if !inside {
            return Err(lost());
        }
        // Tampoco por un enlace que lleve fuera
        let folder = fs::canonicalize(self.folder()?).map_err(|_| lost())?;
        let path = fs::canonicalize(folder.join(&src)).ok().filter(|path| path.starts_with(&folder)).ok_or_else(lost)?;
        if fs::metadata(&path).map_err(|_| lost())?.len() > MOST_PICTURE {
            return Err(self.say("Esa imagen es demasiado grande", "That picture is too large"));
        }
        let bytes = fs::read(path).map_err(|_| lost())?;
        let mime = kind_of(&bytes).ok_or_else(lost)?;
        Ok(json!({ "mime": mime, "data": BASE64_STANDARD.encode(bytes) }))
    }
}

/* ---------- Archivos ---------- */

fn is_note(name: &str) -> bool {
    !name.starts_with(['.', '~']) && name.len() > 3 && name.get(name.len() - 3..).is_some_and(|end| end.eq_ignore_ascii_case(".md"))
}

/// Su nombre sin el `.md`
fn stem(id: &str) -> &str {
    id.get(..id.len().saturating_sub(3)).unwrap_or(id)
}

fn stem_of(folder: &Path) -> String {
    folder.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn millis(at: SystemTime) -> u64 {
    at.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |since| since.as_millis() as u64)
}

/// Es ese nombre, o ese con un número detrás porque ya había otro
fn is_name(stem: &str, name: &str) -> bool {
    stem.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.strip_prefix(' ').is_some_and(|n| (1..4).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit())))
}

/// Un nombre que no tenga nadie, menos `own`, que es quien lo va a llevar
fn free(folder: &Path, name: &str, own: &str) -> String {
    let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
    (1..).map(|n| if n > 1 { format!("{name} {n}.md") } else { format!("{name}.md") }).find(|id| same(id, own) || !folder.join(id).exists()).expect("alguno queda")
}

/// Lo que dice la lista de una. La que está solo en la nube no se abre: habría que descargarla.
fn glance(path: &Path, meta: &Metadata) -> Gist {
    let paper = (meta.len() <= MOST && is_here(meta)).then(|| fs::read(path).ok().and_then(Paper::from)).flatten();
    let (title, note) = paper.as_ref().map(|paper| gist(&paper.text)).unwrap_or_default();
    Gist { title, note, version: paper.map(|paper| paper.version).unwrap_or_default() }
}

#[cfg(windows)]
fn is_here(meta: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const OFFLINE: u32 = 0x1000;
    const RECALL_ON_OPEN: u32 = 0x4_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x40_0000;
    meta.file_attributes() & (OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS) == 0
}

#[cfg(not(windows))]
fn is_here(_: &Metadata) -> bool {
    true
}

/// Lo escribe aparte y luego lo cambia por el que había: si se va la luz o se llena el disco, el de antes sigue entero
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    // Con ese nombre, ni OneDrive lo sube ni sale en la lista
    let draft = path.with_file_name(format!("~${}.tmp", path.file_name().unwrap_or_default().to_string_lossy()));
    let made = File::create(&draft).and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()));
    if made.is_err() {
        let _ = fs::remove_file(&draft);
        return made;
    }
    let swap = || if path.exists() { system::replace(path, &draft) } else { fs::rename(&draft, path) };
    let mut done = swap();
    // La estará mirando un antivirus o la nube: en un momento la suelta
    for wait in [20, 60, 180] {
        if done.is_ok() {
            return done;
        }
        thread::sleep(Duration::from_millis(wait));
        done = swap();
    }
    // Hay quien la tiene abierta y no deja cambiarla por otra, pero sí escribir en ella. Sitio hay: lo otro ha cabido.
    if done.is_err() && path.exists() {
        done = fs::write(path, bytes);
        let _ = fs::remove_file(&draft);
    }
    done
}

/// Qué clase de imagen es, por cómo empieza
fn kind_of(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some("image/webp"),
        _ => None,
    }
}

/// `una%20foto.png`, como lo escriben otros programas
fn decode(src: &str) -> String {
    let (bytes, mut out, mut at) = (src.as_bytes(), Vec::new(), 0);
    while at < bytes.len() {
        let code = (bytes[at] == b'%').then(|| src.get(at + 1..at + 3).and_then(|hex| u8::from_str_radix(hex, 16).ok())).flatten();
        out.push(code.unwrap_or(bytes[at]));
        at += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).unwrap_or_else(|_| src.to_owned())
}

#[cfg(test)]
mod tests;
