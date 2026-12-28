use std::{env, fs, path::PathBuf};
use serde_json::Value;

fn main() {
    // Solo estos textos hacen falta antes de que arranque la tarjeta.
    println!("cargo:rerun-if-changed=../idiomas");
    let mut languages = serde_json::Map::new();
    for file in fs::read_dir("../idiomas").unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "json") { continue; }
        let code = path.file_stem().unwrap().to_str().unwrap();
        let data: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let mut menu = data["messages"].as_object().unwrap().clone();
        menu.retain(|key, _| key.starts_with("tray.") || key == "common.hide");
        languages.insert(code.to_owned(), Value::Object(menu));
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("tray.json"), Value::Object(languages).to_string()).unwrap();
    tauri_build::build()
}
