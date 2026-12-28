//! Una ventana de mentira, para las pruebas: lo que enseña está en un archivo, y lo que se
//! le hace se apunta en otro.

use std::io::Write;
use std::path::PathBuf;
use std::{env, fs};

use serde::Deserialize;

use super::page::{Node, Spot};

pub struct Eyes(PathBuf);

#[derive(Deserialize)]
struct Shown {
    program: String,
    hidden: bool,
    tree: Node,
}

impl Eyes {
    pub fn open() -> Result<Self, String> {
        env::var_os("STEERBAR_VENTANA").map(|path| Self(path.into())).ok_or_else(|| "solo en Windows".into())
    }

    fn shown(&self) -> Option<Shown> {
        serde_json::from_slice(&fs::read(&self.0).ok()?).ok()
    }

    fn done(&self, what: &str, text: &str) -> Result<(), String> {
        let line = serde_json::json!([what, text]).to_string() + "\n";
        fs::OpenOptions::new().append(true).create(true).open(self.0.with_extension("hecho")).and_then(|mut file| file.write_all(line.as_bytes())).map_err(|e| e.to_string())
    }

    pub fn windows(&mut self, program: &str) -> Vec<isize> {
        self.shown().filter(|shown| shown.program == program).map(|_| 1).into_iter().collect()
    }

    pub fn title(&self, _: isize) -> String {
        self.shown().map(|shown| shown.tree.name).unwrap_or_default()
    }

    pub fn is_hidden(&self, _: isize) -> bool {
        self.shown().is_some_and(|s| s.hidden)
    }

    pub fn read(&mut self, _: isize) -> Option<Node> {
        Some(self.shown()?.tree)
    }

    pub fn nudge(&mut self, _: isize) {
        let _ = self.done("despierta", "");
    }

    pub fn write(&mut self, _: isize, nth: usize, text: &str) -> Result<(), String> {
        self.done(&format!("escribe{}", if nth > 0 { format!(" en {nth}") } else { String::new() }), text)
    }

    pub fn press(&mut self, _: isize, spot: &Spot) -> Result<(), String> {
        self.done("pulsa", &spot.name)
    }
}
