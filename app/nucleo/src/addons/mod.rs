//! Los plugins: lo que se le añade a Steerbar sin tocar Steerbar. Cada uno es una carpeta dentro de
//! `plugins` con su `steerbar.json`, y puede traer un agente nuevo, páginas que se abren en el lienzo,
//! apariencias o un programa que escucha lo que hacen los demás.
//!
//! Un programa de un plugin hace lo mismo que cualquier otro del ordenador. Por eso uno nuevo sale
//! apagado, solo lo enciende la persona, y si su carpeta cambia después hay que darlo por bueno otra vez.

mod catalog;
mod manifest;
mod page;
mod process;
mod runner;
mod session;
mod skin;
mod store;

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use bytes::Bytes;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::hub::Hub;
use crate::note;
use manifest::Manifest;
pub use page::Order as PageOrder;
use runner::{Health, Painted, Run, Spec};

/// Lo que se recuerda de una vez para otra
#[derive(Default, Serialize, Deserialize)]
struct Saved {
    /// Los encendidos, con la huella que tenían al encenderlos. Si está vacía se apunta la que
    /// tengan al verlos: así los enciende quien los instala.
    #[serde(default)]
    on: BTreeMap<String, String>,
    /// La apariencia puesta, como `plugin/apariencia`
    #[serde(default)]
    skin: String,
}

struct Found {
    folder: PathBuf,
    print: String,
    manifest: Result<Manifest, String>,
}

/// Las huellas de cada carpeta la última vez que se leyó entera: la rápida y la de verdad
type Prints = HashMap<PathBuf, (String, String)>;

#[derive(Default)]
struct Shelf {
    catalog: catalog::Catalog,
    /// Por su `id` o, si no se entiende, por el nombre de su carpeta
    found: BTreeMap<String, Found>,
    runs: HashMap<String, (String, Run)>,
    prints: Prints,
    saved: Saved,
    /// Si la tarjeta sale ahora mismo en las capturas de pantalla
    captured: bool,
}

pub struct Addons {
    hub: Arc<Hub>,
    /// Donde Steerbar guarda lo suyo
    home: PathBuf,
    shelf: Mutex<Shelf>,
    /// Una sustitución y un encendido no pueden cruzarse mientras se cierra el programa.
    changes: Mutex<()>,
    /// Para que dos cambios seguidos no le lleguen a la tarjeta del revés
    telling: Mutex<()>,
    /// En qué idioma está la tarjeta. Lo que cuentan los plugins se lee en ella.
    language: Arc<Mutex<String>>,
    me: Weak<Addons>,
}

#[derive(Deserialize)]
pub struct Wish {
    action: String,
    #[serde(default)]
    id: String,
    /// La huella vista en la tarjeta, de la carpeta para encender o del destino para descargar.
    print: Option<String>,
}

/// Dónde está la tarjeta, para el plugin que pinta detrás. Solo medidas: ni lo que pone, ni de quién es.
#[derive(Deserialize)]
pub struct Backdrop {
    /// La apariencia que lleva puesta
    chosen: String,
    pieces: Vec<Piece>,
}

/// En píxeles de la pantalla, desde la esquina de la ventana de Steerbar
#[derive(Deserialize, Serialize)]
struct Piece {
    part: Part,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    radius: i32,
    /// Cuánto se ve, de 0 a 1, mientras sale o se va
    opacity: f64,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Part {
    Card,
    Rail,
    Panel,
    Bar,
    Tab,
}

/// Las piezas que se cuentan, como mucho
const MAX_PIECES: usize = 12;

impl Addons {
    pub fn new(hub: Arc<Hub>, home: PathBuf) -> Arc<Self> {
        // Sin ventana que diga otra cosa, la tarjeta sale en español
        let language = Arc::new(Mutex::new("es".to_owned()));
        Arc::new_cyclic(|me| Self { hub, home, shelf: Mutex::default(), changes: Mutex::default(), telling: Mutex::default(), language, me: me.clone() })
    }

    /// Se lo dice a los que ya están abiertos. Los demás lo sabrán al abrirse. Devuelve si es otro.
    pub fn set_language(&self, language: &str) -> bool {
        let shelf = self.lock();
        let before = std::mem::replace(&mut *self.language.lock().unwrap_or_else(|e| e.into_inner()), language.to_owned());
        if before != language {
            shelf.runs.values().for_each(|(_, run)| run.set_language(language));
        }
        before != language
    }

    pub fn language(&self) -> String {
        self.language.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Las listas de páginas de los que están en marcha
    pub fn pages(&self) -> Value {
        self.lock().runs.values().filter_map(|(_, run)| run.pages()).collect()
    }

    /// El lienzo le pide a un plugin algo de una página suya, y se espera a que conteste
    pub fn page(&self, id: &str, order: &PageOrder) -> Result<Value, String> {
        let answer = {
            let shelf = self.lock();
            let (_, run) = shelf.runs.get(id).ok_or("Ese plugin está apagado")?;
            run.page(order)
        };
        answer()
    }

    /// Dónde se ponen los plugins
    fn folder(&self) -> PathBuf {
        self.home.join("plugins")
    }

    /// Con `sure` se lee todo. Sin él, lo que parece igual que la última vez se da por igual.
    fn scan(&self, shelf: &mut Shelf, sure: bool) {
        if sure {
            shelf.prints.clear();
        }
        shelf.found = found_in(&self.folder(), &mut shelf.prints);
    }

    fn keep(&self, shelf: &Shelf) {
        let draft = self.home.join("plugins.json.tmp");
        let done = serde_json::to_vec_pretty(&shelf.saved).map_err(std::io::Error::other).and_then(|file| fs::write(&draft, file)).and_then(|()| fs::rename(&draft, self.home.join(FILE)));
        if done.is_err() {
            note("No se ha podido guardar qué plugins están encendidos");
        }
    }

    fn lock(&self) -> MutexGuard<'_, Shelf> {
        self.shelf.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Mira qué plugins hay y abre los que la persona dejó encendidos
    pub fn start(&self) {
        let _ = fs::create_dir_all(self.folder());
        let mut shelf = self.lock();
        shelf.catalog = catalog::Catalog::load(&self.home);
        shelf.saved = fs::read(self.home.join(FILE)).ok().and_then(|file| serde_json::from_slice(&file).ok()).unwrap_or_default();
        self.scan(&mut shelf, true);
        // Los que se encendieron con la huella de antes y siguen igual no tienen que darse por buenos otra vez
        let same = |id: &str, print: &str| shelf.found.get(id).filter(|found| manifest::quick_print_of(&found.folder).is_ok_and(|quick| quick == print)).map(|found| found.print.clone());
        let renewed: Vec<(String, String)> = shelf.saved.on.iter().filter_map(|(id, print)| Some((id.clone(), same(id, print)?))).collect();
        if !renewed.is_empty() {
            shelf.saved.on.extend(renewed);
            self.keep(&shelf);
        }
        let fresh: Vec<(String, String)> = shelf.saved.on.iter().filter(|(_, print)| print.is_empty()).filter_map(|(id, _)| Some((id.clone(), shelf.found.get(id)?.print.clone()))).collect();
        if !fresh.is_empty() {
            shelf.saved.on.extend(fresh);
            self.keep(&shelf);
        }
        let ready: Vec<String> = shelf.found.iter().filter(|(id, found)| shelf.saved.on.get(*id) == Some(&found.print)).map(|(id, _)| id.clone()).collect();
        note(&format!("Plugins: {} en su carpeta, {} encendidos", shelf.found.len(), ready.len()));
        for id in ready {
            self.open(&mut shelf, &id);
        }
        drop(shelf);
        self.tell();
    }

    /// Lo que la persona pide desde la tarjeta
    pub fn wish(&self, wish: &Wish) -> Result<Value, String> {
        let id = &*wish.id;
        let _turn = matches!(&*wish.action, "on" | "off" | "remove").then(|| self.changes.lock().unwrap_or_else(|e| e.into_inner()));
        match &*wish.action {
            "list" => self.scan(&mut self.lock(), false),
            "folder" if id.is_empty() => show(&self.folder()),
            // La de sus páginas, que dice él dónde está
            "folder" => {
                let folder = self.lock().runs.get(id).and_then(|(_, run)| Some(PathBuf::from(run.pages()?["folder"].as_str()?)));
                show(&folder.filter(|folder| folder.is_absolute() && folder.is_dir()).ok_or("No encuentro la carpeta donde las guarda")?);
            }
            "on" => self.turn_on(id, wish.print.as_deref())?,
            "off" => {
                let run = {
                    let mut shelf = self.lock();
                    shelf.saved.on.remove(id);
                    self.keep(&shelf);
                    shelf.runs.remove(id)
                };
                if let Some((_, run)) = run {
                    run.stop();
                }
                note(&format!("Plugin {id} apagado"));
            }
            "add" | "update" => {
                let done = self.install(id, wish.print.as_deref(), wish.action == "update");
                self.tell();
                done?;
                note(&format!("Plugin {id} puesto"));
                return Ok(self.state());
            }
            "catalog" => catalog::Catalog::refresh(self)?,
            "remove" => {
                let done = self.remove(id);
                self.tell();
                done?;
            }
            "skin" => {
                let mut shelf = self.lock();
                self.scan(&mut shelf, false);
                if !id.is_empty() && shelf.skin(id).is_none() {
                    return Err("Esa apariencia ya no está".into());
                }
                // Entre dos del mismo plugin sigue pintando: ya sabrá cuál es con lo siguiente que se le diga
                if owner_of(&shelf.saved.skin) != owner_of(id) && let Some(run) = shelf.backdrop() {
                    run.backdrop(None);
                }
                id.clone_into(&mut shelf.saved.skin);
                self.keep(&shelf);
            }
            other => return Err(format!("No sé hacer «{other}» con un plugin")),
        }
        self.tell();
        Ok(self.state())
    }

    /// Lo enciende tal como está ahora mismo. Si ya estaba, lo cierra antes y vuelve a empezar.
    fn turn_on(&self, id: &str, seen: Option<&str>) -> Result<(), String> {
        let before = {
            let mut shelf = self.lock();
            self.scan(&mut shelf, true);
            let found = shelf.found.get(id).ok_or("Ese plugin ya no está en su carpeta")?;
            if let Err(why) = &found.manifest {
                return Err(why.clone());
            }
            let print = found.print.clone();
            if seen.is_some_and(|seen| seen != print) {
                drop(shelf);
                self.tell();
                return Err("Su carpeta ha cambiado mientras lo mirabas. Repásalo y vuelve a pulsar".into());
            }
            shelf.saved.on.insert(id.to_owned(), print);
            self.keep(&shelf);
            shelf.runs.remove(id)
        };
        // Sin el cerrojo: al cerrarse avisa de cómo está, y para eso lo necesita
        if let Some((_, run)) = before {
            run.stop();
        }
        self.open(&mut self.lock(), id);
        note(&format!("Plugin {id} encendido"));
        Ok(())
    }

    /// Closes it, forgets it and removes its folder. If one of its themes is in use, it goes too.
    fn remove(&self, id: &str) -> Result<(), String> {
        let (folder, run) = {
            let mut shelf = self.lock();
            self.scan(&mut shelf, false);
            let folder = shelf.found.get(id).ok_or("Ese plugin ya no está en su carpeta")?.folder.clone();
            shelf.saved.on.remove(id);
            if owner_of(&shelf.saved.skin) == id {
                shelf.saved.skin.clear();
            }
            self.keep(&shelf);
            (folder, shelf.runs.remove(id))
        };
        // Without holding the lock: on closing it reports its state, and it needs the lock for that
        if let Some((_, run)) = run {
            run.stop();
        }
        let done = store::remove(&folder, &self.data_of(id));
        self.scan(&mut self.lock(), false);
        note(&format!("Plugin {id}: {}", if done.is_ok() { "quitado" } else { "no se ha podido quitar su carpeta" }));
        done
    }

    /// Where it keeps its own data
    fn data_of(&self, id: &str) -> PathBuf {
        self.home.join("plugins-datos").join(id)
    }

    fn open(&self, shelf: &mut Shelf, id: &str) {
        let Some(Found { folder, print, manifest: Ok(m) }) = shelf.found.get(id) else { return };
        if m.run.is_empty() || shelf.runs.contains_key(id) {
            return;
        }
        let spec = Spec {
            id: id.to_owned(),
            folder: folder.clone(),
            print: print.clone(),
            data: self.data_of(id),
            run: m.run.clone(),
            agent: m.agent.is_some(),
            can: m.agent.as_ref().map(|a| a.can.clone()).unwrap_or_default(),
            listens: m.listens,
            backdrop: m.backdrop,
            pages: m.pages.is_some(),
            language: self.language.clone(),
        };
        let me = self.me.clone();
        let run = Run::start(spec, self.hub.clone(), move || if let Some(me) = me.upgrade() { me.tell() });
        shelf.runs.insert(id.to_owned(), (print.clone(), run));
    }

    /// Le dice dónde está la tarjeta al plugin que pinta detrás. Con `window` a cero, no se ve.
    pub fn backdrop(&self, frame: &Backdrop, window: isize) -> Painted {
        let shelf = self.lock();
        // La tarjeta puede no haberse enterado aún de que ha cambiado
        let Some((_, skin)) = frame.chosen.split_once('/').filter(|_| frame.chosen == shelf.saved.skin) else { return Painted::default() };
        let Some(run) = shelf.backdrop() else { return Painted::default() };
        let pieces = &frame.pieces[..frame.pieces.len().min(MAX_PIECES)];
        let seen = window != 0 && !pieces.is_empty();
        run.backdrop(seen.then(|| json!({ "type": "backdrop", "hwnd": window, "pid": std::process::id(), "skin": skin, "captured": shelf.captured, "pieces": pieces })))
    }

    /// La tarjeta sale en las capturas, o ha dejado de salir. Al volver ya va igual lo que un plugin pinte
    /// detrás: lo siguiente puede ser la captura de un agente.
    pub fn captured(&self, yes: bool) {
        let done = {
            let mut shelf = self.lock();
            shelf.captured = yes;
            shelf.backdrop().and_then(|run| run.captured(yes))
        };
        // Volver a salir no corre prisa
        if !yes && let Some(done) = done {
            done();
        }
    }

    /// Todo lo que la tarjeta necesita saber de los plugins
    pub fn state(&self) -> Value {
        let shelf = self.lock();
        let agents: Vec<Value> = shelf.found.iter().filter(|(id, _)| shelf.runs.contains_key(*id)).filter_map(|(id, found)| {
            let m = found.manifest.as_ref().ok()?;
            let agent = m.agent.as_ref()?;
            Some(json!({ "id": id, "name": m.name, "color": agent.color, "icon": agent.icon, "can": agent.can, "print": found.print }))
        }).collect();
        let all: Vec<Value> = shelf.found.iter().map(|(id, found)| shelf.view(id, found)).collect();
        // The ones made by Steerbar that aren't here yet
        let offers = shelf.catalog.offers(|id| shelf.found.contains_key(id));
        json!({ "agents": agents, "all": all, "skin": shelf.skin(&shelf.saved.skin), "chosen": shelf.saved.skin, "offers": offers })
    }

    fn tell(&self) {
        let _turn = self.telling.lock().unwrap_or_else(|e| e.into_inner());
        let mut news = json!({ "type": "addons" });
        news["addons"] = self.state();
        self.hub.teller()(news);
    }

    /// Una imagen de un plugin, si es de las que él ha declarado
    pub fn image(&self, id: &str, name: &str) -> Option<(&'static str, Bytes)> {
        let path = {
            let shelf = self.lock();
            let found = shelf.found.get(id)?;
            let shown = found.manifest.as_ref().ok()?.shows(name);
            shown.then(|| manifest::inside(&found.folder, name).ok())??
        };
        Some((manifest::mime(name)?, fs::read(path).ok()?.into()))
    }
}

const FILE: &str = "plugins.json";

/// De qué plugin es una apariencia
fn owner_of(skin: &str) -> &str {
    skin.split_once('/').map_or("", |(owner, _)| owner)
}

/// Los plugins de una carpeta. Lo que está en marcha sigue igual hasta que la persona lo recargue.
fn found_in(plugins: &Path, prints: &mut Prints) -> BTreeMap<String, Found> {
    let mut all = BTreeMap::new();
    let mut folders: Vec<PathBuf> = fs::read_dir(plugins).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    folders.sort();
    prints.retain(|folder, _| folders.contains(folder));
    let mut print_of = |folder: &Path| {
        let quick = manifest::quick_print_of(folder)?;
        if let Some((_, print)) = prints.get(folder).filter(|(before, _)| *before == quick) {
            return Ok(print.clone());
        }
        let print = manifest::print_of(folder)?;
        prints.insert(folder.to_owned(), (quick, print.clone()));
        Ok::<_, String>(print)
    };
    for folder in folders {
        let name = folder.file_name().unwrap_or_default().to_string_lossy().into_owned();
        // Una carpeta que empieza por un punto está a medio copiar
        if name.starts_with('.') {
            continue;
        }
        let read = Manifest::read(&folder).and_then(|m| Ok((m, print_of(&folder)?)));
        let (id, print, manifest) = match read {
            // Con un punto delante no choca con el «id» de otro
            Ok((m, _)) if all.contains_key(&m.id) => (format!(".{name}"), String::new(), Err(format!("Ya hay otro plugin que se llama «{}»", m.id))),
            Ok((m, print)) => (m.id.clone(), print, Ok(m)),
            Err(why) => (format!(".{name}"), String::new(), Err(why)),
        };
        all.insert(id, Found { folder, print, manifest });
    }
    all
}

/// Abre una carpeta en el explorador de archivos
fn show(folder: &Path) {
    let program = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = std::process::Command::new(program).arg(folder).spawn();
}

impl Shelf {
    /// El que pinta detrás de la tarjeta: el de la apariencia puesta, si está encendido y sigue como cuando se
    /// dio por bueno
    fn backdrop(&self) -> Option<&Run> {
        let (owner, skin) = self.saved.skin.split_once('/')?;
        let entry = self.found.get(owner)?;
        let manifest = entry.manifest.as_ref().ok()?;
        let (print, run) = self.runs.get(owner)?;
        (manifest.backdrop && print == &entry.print && manifest.skins.iter().any(|s| s.id == skin)).then_some(run)
    }

    /// Una apariencia entera, con de quién es para poder pedir sus imágenes
    fn skin(&self, chosen: &str) -> Option<Value> {
        let (id, skin) = chosen.split_once('/')?;
        if id == skin::HOUSE {
            let mut all = Some(&*skin::LIGHT).filter(|s| s.id == skin)?.full();
            all["plugin"] = id.into();
            all["print"] = "".into();
            return Some(all);
        }
        let found = self.found.get(id)?;
        let mut all = found.manifest.as_ref().ok()?.skins.iter().find(|s| s.id == skin)?.full();
        all["plugin"] = id.into();
        // Con otra huella, sus imágenes pueden ser otras
        all["print"] = found.print.clone().into();
        Some(all)
    }

    fn view(&self, id: &str, found: &Found) -> Value {
        let m = match &found.manifest {
            Ok(m) => m,
            Err(why) => return json!({ "id": id, "name": id.trim_start_matches('.'), "state": "wrong", "problem": why, "on": false, "skins": [] }),
        };
        let mut view = m.view();
        if let Some(new) = self.catalog.find(id).filter(|p| p.can_update(found)) {
            view["update"] = json!({ "version": new.version, "print": new.print });
        }
        let on = self.saved.on.get(id);
        let run = self.runs.get(id);
        let (state, problem) = match run.map(|(_, run)| run.health()) {
            Some(Health::Opening) => ("opening", String::new()),
            Some(Health::On) => ("on", String::new()),
            Some(Health::Again(why)) => ("again", why),
            Some(Health::Broken(why)) => ("broken", why),
            None => ("off", String::new()),
        };
        view["state"] = state.into();
        view["problem"] = problem.into();
        view["on"] = on.is_some().into();
        view["print"] = found.print.clone().into();
        // Su carpeta ya no es la que la persona dio por buena
        view["changed"] = (!m.run.is_empty() && on.is_some_and(|print| run.map_or(print, |(print, _)| print) != &found.print)).into();
        view
    }
}

#[cfg(test)]
mod tests;
