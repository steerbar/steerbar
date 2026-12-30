//! Solo las fichas del catálogo firmado pueden convertirse en descargas. La dirección se construye aquí.
//! La copia inicial describe la descarga ya publicada con la 1.2.0 y no cambia al compilar plugins.

use std::{collections::HashSet, fs, path::Path};

use minisign_verify::{PublicKey, Signature};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{manifest, store};

const KEY: &str = include_str!("../../../ventana/firma.pub");
const CACHE: &str = "catalogo-plugins.json";
const MAX: u64 = 1024 * 1024;
const INVALID: &str = "No se ha podido verificar el catálogo de plugins";
const OLD: &str = "El catálogo de plugins es anterior al que ya tienes";
const BASE: &str = include_str!("base.json");
// Las páginas son una extensión opcional de la API 1. Solo se ofrecen si hay lienzo.
const PAGES: bool = true;

#[derive(Deserialize)]
struct Envelope {
    payload: String,
    signature: String,
}

#[derive(Deserialize)]
pub(super) struct Catalog {
    schema: u32,
    serial: u64,
    plugins: Vec<Offer>,
}

#[derive(Clone, Deserialize)]
pub(super) struct Offer {
    pub id: String,
    api: u32,
    name: String,
    pub version: String,
    description: String,
    translations: manifest::Translations,
    agent: bool,
    pages: bool,
    pub print: String,
    previous: Vec<String>,
    pub sha256: String,
    pub size: u64,
}

fn version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.split('.');
    let mut numbers = [0; 3];
    for n in &mut numbers {
        let part = parts.next()?;
        *n = part.parse().ok()?;
        if n.to_string() != part {
            return None;
        }
    }
    parts.next().is_none().then_some(numbers)
}

fn hex(text: &str, len: usize) -> bool {
    text.len() == len && text.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}

fn fingerprint(text: &str) -> bool {
    text.strip_prefix("2-").is_some_and(|s| hex(s, 32))
}

impl Offer {
    fn valid(&self) -> bool {
        manifest::available(&self.id) && self.api > 0 && !self.name.trim().is_empty()
            && self.version.len() <= 20 && version(&self.version).is_some()
            && (1..=128 * MAX).contains(&self.size) && hex(&self.sha256, 64)
            && fingerprint(&self.print) && self.previous.iter().all(|p| fingerprint(p))
    }

    fn supported(&self) -> bool {
        self.api <= manifest::API && (!self.pages || PAGES)
    }

    pub fn original(&self) -> bool {
        Catalog::default().find(&self.id).is_some_and(|p| p.sha256 == self.sha256 && p.print == self.print)
    }

    pub fn replaces(&self, installed: &str, print: &str) -> bool {
        let Some(current) = version(installed) else { return false };
        version(&self.version).is_some_and(|next| current < next) && self.previous.iter().any(|known| known == print)
    }

    fn view(&self) -> Value {
        json!({
            "id": self.id, "name": self.name, "version": self.version, "print": self.print,
            "description": self.description, "translations": self.translations, "agent": self.agent, "pages": self.pages
        })
    }
}

impl Default for Catalog {
    fn default() -> Self {
        Self::parse(BASE).expect("base.json")
    }
}

impl Catalog {
    fn parse(payload: &str) -> Option<Self> {
        let list: Self = serde_json::from_str(payload).ok()?;
        let mut ids = HashSet::new();
        if list.schema != 1 || !list.plugins.iter().all(|p| p.valid() && ids.insert(&p.id)) {
            return None;
        }
        Some(list)
    }

    fn verified(file: &Path) -> Option<Self> {
        if fs::metadata(file).ok()?.len() > MAX {
            return None;
        }
        let signed: Envelope = serde_json::from_slice(&fs::read(file).ok()?).ok()?;
        let signature = Signature::decode(&signed.signature).ok()?;
        if signature.trusted_comment() != "Steerbar plugins-v1" {
            return None;
        }
        let key = KEY;
        #[cfg(all(feature = "pretend", debug_assertions))]
        let key = std::env::var("STEERBAR_CATALOGO_PUB").unwrap_or_else(|_| key.to_owned());
        let public = PublicKey::from_base64(key.trim()).ok()?;
        public.verify(signed.payload.as_bytes(), &signature, false).ok()?;
        Self::parse(&signed.payload).filter(|c| c.serial > 0)
    }

    pub fn load(home: &Path) -> Self {
        Self::verified(&home.join(CACHE)).unwrap_or_default()
    }

    pub fn refresh(addons: &super::Addons) -> Result<(), String> {
        let draft = store::Draft::new(&addons.home)?;
        let file = draft.path().join("catalog.json");
        store::fetch("plugins-v1/catalog.json", &file, MAX)?;
        let next = Self::verified(&file).ok_or(INVALID)?;
        let mut shelf = addons.lock();
        if next.serial < shelf.catalog.serial {
            return Err(OLD.into());
        }
        if next.serial > shelf.catalog.serial {
            fs::rename(file, addons.home.join(CACHE)).map_err(store::explain)?;
            shelf.catalog = next;
        }
        Ok(())
    }

    pub fn find(&self, id: &str) -> Option<&Offer> {
        self.plugins.iter().find(|p| p.id == id && p.supported())
    }

    pub fn offers(&self, installed: impl Fn(&str) -> bool) -> Vec<Value> {
        self.plugins.iter().filter(|p| p.supported() && !installed(&p.id)).map(Offer::view).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sin_red_se_ofrece_la_descarga_original() {
        let list = Catalog::default();
        let offers = list.offers(|_| false);
        assert_eq!(offers.iter().map(|one| one["id"].as_str().unwrap()).collect::<Vec<_>>(), ["hyperglass-live", "hermes"]);
        assert_eq!(list.offers(|id| id == "hyperglass-live")[0]["id"], "hermes");
        assert!(list.offers(|_| true).is_empty());
        assert!(offers.iter().all(|one| one["translations"]["en"]["description"].is_string()));
        assert_eq!(offers[0]["version"], "1.0.0");
        assert!(list.find("../pi").is_none());
    }

    #[test]
    fn solo_reemplaza_versiones_conocidas_y_anteriores() {
        let mut plugin = Catalog::default().plugins.remove(0);
        plugin.previous.push(plugin.print.clone());
        plugin.version = "1.10.0".into();
        assert!(plugin.replaces("1.9.9", &plugin.print));
        for v in ["1.10.0", "2.0.0", "1.1", "1.1.0-beta", "01.2.0", ""] {
            assert!(!plugin.replaces(v, &plugin.print));
        }
        assert!(!plugin.replaces("1.0.0", "local"));
    }

    #[test]
    fn rechaza_fichas_peligrosas_y_omite_las_incompatibles() {
        let mut value: Value = serde_json::from_str(BASE).unwrap();
        let mut other = value["plugins"][0].clone();
        other["id"] = json!("pi");
        value["plugins"].as_array_mut().unwrap().push(other);
        for (field, bad) in [("id", json!("../otra")), ("id", json!("pi")), ("id", json!("claude")), ("size", json!(0)), ("sha256", json!("url"))] {
            let mut list = value.clone();
            list["plugins"][0][field] = bad;
            assert!(Catalog::parse(&list.to_string()).is_none());
        }
        value["plugins"][0]["api"] = json!(manifest::API + 1);
        let list = Catalog::parse(&value.to_string()).unwrap();
        assert!(list.find("hyperglass-live").is_none() && list.find("pi").is_some());
    }
}
