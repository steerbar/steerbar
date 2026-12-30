use super::*;

struct Place(PathBuf);

impl Drop for Place {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Place {
    /// Una carpeta de Documentos vacía, y nadie que mire la de verdad
    fn new(name: &str) -> (Self, Shelf) {
        let home = std::env::temp_dir().join(format!("steerbar-notas-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("datos")).unwrap();
        fs::create_dir_all(home.join("Documentos")).unwrap();
        let shelf = Shelf::new(home.join("datos"), Some(home.join("Documentos")));
        (Self(home), shelf)
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join("Documentos/Notas de Steerbar").join(name)
    }

    fn put(&self, name: &str, text: &str) {
        fs::create_dir_all(self.at("")).unwrap();
        fs::write(self.at(name), text).unwrap();
    }

    fn text(&self, name: &str) -> String {
        fs::read_to_string(self.at(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
    }

    fn all(&self) -> Vec<String> {
        let mut all: Vec<String> = fs::read_dir(self.at("")).into_iter().flatten().flatten().map(|entry| entry.file_name().into_string().unwrap()).collect();
        all.sort();
        all
    }
}

fn save(shelf: &mut Shelf, page: &Value, text: &str) -> Value {
    shelf.answer(&json!({ "do": "save", "page": page["id"].as_str().unwrap_or_default(), "version": page["version"].as_str().unwrap_or_default(), "text": text })).unwrap()
}

fn open(shelf: &mut Shelf, id: &str) -> Value {
    shelf.answer(&json!({ "do": "open", "page": id })).unwrap()["page"].clone()
}

fn close(shelf: &mut Shelf, page: &Value) {
    shelf.answer(&json!({ "do": "close", "page": page["id"] })).unwrap();
}

#[test]
fn una_nueva_es_un_archivo_que_se_llama_como_su_titulo_cuando_deja_de_cambiar() {
    let (place, mut shelf) = Place::new("nueva");
    let list = shelf.list();
    assert_eq!((list.folder, list.pages), (String::new(), json!([])), "sin notas no hay ni carpeta");
    let one = save(&mut shelf, &json!({}), "# Via\n")["page"].clone();
    assert_eq!((one["id"].as_str(), one.get("text")), (Some("Via.md"), None));
    let two = save(&mut shelf, &one, "# Viaje: Lisboa\n")["page"].clone();
    assert_eq!(two["id"], "Via.md", "todavía se está escribiendo");
    let three = save(&mut shelf, &two, "# Viaje: Lisboa\n- billetes\n")["page"].clone();
    assert_eq!((three["id"].as_str(), place.all()), (Some("Viaje Lisboa.md"), vec!["Viaje Lisboa.md".to_owned()]));
    let four = save(&mut shelf, &three, "# Viaje a Oporto\n- billetes\n")["page"].clone();
    close(&mut shelf, &four);
    assert_eq!(place.all(), ["Viaje a Oporto.md"], "y al cerrarla, el que tenga");
    assert_eq!(place.text("Viaje a Oporto.md"), "# Viaje a Oporto\n- billetes\n");

    // Otra que se llama igual no la pisa
    let other = save(&mut shelf, &json!({}), "Viaje a Oporto")["page"].clone();
    assert_eq!(other["id"], "Viaje a Oporto 2.md");
    let list = shelf.list();
    assert_eq!(list.pages.as_array().unwrap().iter().map(|page| (page["title"].as_str().unwrap(), page["note"].as_str().unwrap())).collect::<Vec<_>>(), [("Viaje a Oporto", ""), ("Viaje a Oporto", "billetes")]);
    assert_eq!(PathBuf::from(list.folder), place.at("").components().collect::<PathBuf>());
}

#[test]
fn el_nombre_que_no_puso_esto_no_se_toca() {
    let (place, mut shelf) = Place::new("ajena");
    place.put("lista de ana.md", "# Compra\n");
    let page = open(&mut shelf, "lista de ana.md");
    let page = save(&mut shelf, &page, "# Cena\n")["page"].clone();
    let page = save(&mut shelf, &page, "# Cena\n- pan\n")["page"].clone();
    close(&mut shelf, &page);
    assert_eq!(place.all(), ["lista de ana.md"]);
    // Si se llamaba como su título, cambia con él, también al cambiar solo las mayúsculas
    place.put("compra.md", "compra\n");
    let page = open(&mut shelf, "compra.md");
    let page = save(&mut shelf, &page, "Compra\n")["page"].clone();
    close(&mut shelf, &page);
    assert_eq!(place.all(), ["Compra.md", "lista de ana.md"]);
}

#[test]
fn si_otro_programa_la_ha_cambiado_se_quedan_las_dos() {
    let (place, mut shelf) = Place::new("dos");
    place.put("Compra.md", "# Compra\n");
    let page = open(&mut shelf, "Compra.md");
    // Lo que se guarda desde aquí no es otro programa, aunque la respuesta se haya perdido por el camino
    save(&mut shelf, &page, "# Compra\n- pan\n");
    assert_eq!(save(&mut shelf, &page, "# Compra\n- pan\n- sal\n").get("notice"), None);
    place.put("Compra.md", "# Compra\n- leche\n");
    let answer = save(&mut shelf, &page, "# Compra\n- vino\n");
    assert_eq!(answer["page"]["id"], "Compra (otra copia).md");
    assert!(answer["notice"].as_str().unwrap().contains("Se quedan las dos"));
    assert_eq!((place.text("Compra.md"), place.text("Compra (otra copia).md")), ("# Compra\n- leche\n".into(), "# Compra\n- vino\n".into()));
    // Si allí se ha escrito lo mismo, no hay nada que guardar dos veces
    let page = open(&mut shelf, "Compra.md");
    place.put("Compra.md", "# Compra\n- igual\n");
    assert_eq!(save(&mut shelf, &page, "# Compra\n- igual\n")["page"]["id"], "Compra.md");
    // Ni se cambia por un archivo que ya no es una nota
    let page = open(&mut shelf, "Compra.md");
    fs::write(place.at("Compra.md"), [0xff, 0xfe, 0, 1]).unwrap();
    assert_eq!(save(&mut shelf, &page, "# Compra\n- mía\n")["page"]["id"], "Compra (otra copia) 2.md");
    assert!(shelf.answer(&json!({ "do": "open", "page": "Compra.md" })).unwrap_err().contains("no es texto"));
    // Y si la han borrado, se vuelve a hacer
    let page = open(&mut shelf, "Compra (otra copia).md");
    fs::remove_file(place.at("Compra (otra copia).md")).unwrap();
    save(&mut shelf, &page, "# Compra\n- vuelve\n");
    assert_eq!(place.text("Compra (otra copia).md"), "# Compra\n- vuelve\n");
}

#[test]
fn el_archivo_conserva_como_estaba_escrito_y_no_queda_ningun_resto() {
    let (place, mut shelf) = Place::new("estilo");
    place.put("a.md", "\u{feff}# a\r\nuno\r\n");
    let page = open(&mut shelf, "a.md");
    assert_eq!(page["text"], "# a\nuno\n");
    save(&mut shelf, &page, "# a\nuno\ndos\n");
    assert_eq!((place.text("a.md"), place.all()), ("\u{feff}# a\r\nuno\r\ndos\r\n".into(), vec!["a.md".to_owned()]));
    // Lo que es igual no se vuelve a escribir: su fecha es la de antes
    let before = fs::metadata(place.at("a.md")).unwrap().modified().unwrap();
    let page = open(&mut shelf, "a.md");
    save(&mut shelf, &page, "# a\nuno\ndos\n");
    assert_eq!(fs::metadata(place.at("a.md")).unwrap().modified().unwrap(), before);
}

#[test]
fn si_no_se_puede_guardar_lo_dice_y_la_de_antes_sigue_entera() {
    let (place, mut shelf) = Place::new("falla");
    place.put("a.md", "# a\n");
    let page = open(&mut shelf, "a.md");
    // Donde va el borrador ya hay otra cosa: como si no hubiera sitio
    fs::create_dir(place.at("~$a.md.tmp")).unwrap();
    let answer = shelf.answer(&json!({ "do": "save", "page": "a.md", "version": page["version"], "text": "# b\n" }));
    assert!(answer.unwrap_err().starts_with("No se ha podido guardar. "));
    assert_eq!(place.text("a.md"), "# a\n");
}

#[test]
fn la_que_se_deja_vacia_se_va_y_la_que_ya_lo_estaba_no() {
    let (place, mut shelf) = Place::new("vacia");
    place.put("mía.md", "");
    let page = open(&mut shelf, "mía.md");
    close(&mut shelf, &page);
    let page = save(&mut shelf, &json!({}), "# Nada\n")["page"].clone();
    let page = save(&mut shelf, &page, "# \n")["page"].clone();
    close(&mut shelf, &page);
    assert_eq!(place.all(), ["mía.md"]);
    shelf.answer(&json!({ "do": "delete", "page": "mía.md" })).unwrap();
    shelf.answer(&json!({ "do": "delete", "page": "mía.md" })).unwrap();
    assert!(place.all().is_empty());
}

#[test]
fn las_imagenes_van_al_lado_y_solo_se_ven_las_de_dentro() {
    let (place, mut shelf) = Place::new("imagenes");
    let png = [&[0x89, b'P', b'N', b'G', 13, 10, 26, 10][..], &[7; 20]].concat();
    let attach = |shelf: &mut Shelf, mime: &str, bytes: &[u8]| shelf.answer(&json!({ "do": "attach", "page": "", "mime": mime, "data": BASE64_STANDARD.encode(bytes) }));
    let (one, two) = (attach(&mut shelf, "image/png", &png).unwrap(), attach(&mut shelf, "image/png", &png).unwrap());
    let src = one["src"].as_str().unwrap();
    assert!(src.starts_with("imagenes/2") && src.ends_with(".png") && one != two, "{src}");
    assert!(attach(&mut shelf, "image/png", b"<svg>").is_err(), "lo que no es una imagen no se guarda");
    let mut look = |src: &str| shelf.answer(&json!({ "do": "picture", "page": "", "src": src }));
    assert_eq!(look(src).unwrap(), json!({ "mime": "image/png", "data": BASE64_STANDARD.encode(&png) }));
    fs::write(place.at("mi foto.png"), &png).unwrap();
    fs::write(place.0.join("Documentos/fuera.png"), &png).unwrap();
    assert!(look("mi%20foto.png").is_ok() && look("./mi foto.png").is_ok());
    let outside = place.0.join("Documentos/fuera.png");
    for bad in ["../fuera.png", "%2e%2e/fuera.png", outside.to_str().unwrap(), "//servidor/a.png", "\\\\servidor\\a.png", "https://a.b/c.png", "NUL", "com1.png", "no-hay.png", "a.md:b", ""] {
        assert!(look(bad).is_err(), "{bad}");
    }
}

#[test]
fn una_nota_no_se_busca_fuera_de_su_carpeta() {
    let (place, mut shelf) = Place::new("fuera");
    fs::write(place.0.join("Documentos/fuera.md"), "secreto").unwrap();
    place.put("a.md", "a");
    for bad in ["../fuera.md", "..\\fuera.md", "C:\\a.md", "a.txt", "sub/a.md", "con.md", "a.md:x.md", ".md", ""] {
        for what in ["open", "delete"] {
            assert!(shelf.answer(&json!({ "do": what, "page": bad })).is_err(), "{what} {bad}");
        }
        assert!(bad.is_empty() || shelf.answer(&json!({ "do": "save", "page": bad, "text": "x" })).is_err(), "{bad}");
    }
    assert!(place.0.join("Documentos/fuera.md").exists() && place.all() == ["a.md"]);
}

#[test]
fn usa_la_carpeta_que_ya_haya_o_la_que_se_le_diga() {
    let (place, mut shelf) = Place::new("carpeta");
    shelf.spanish = false;
    save(&mut shelf, &json!({}), "One");
    assert!(place.0.join("Documentos/Steerbar notes/One.md").exists());
    shelf.spanish = true;
    save(&mut shelf, &json!({}), "Dos");
    assert!(place.0.join("Documentos/Steerbar notes/Dos.md").exists(), "cambiar de idioma no estrena otra");
    let other = place.0.join("mis notas");
    fs::write(place.0.join("datos/carpeta.txt"), format!("\u{feff}\"{}\"\r\n", other.display())).unwrap();
    save(&mut shelf, &json!({}), "Tres");
    assert!(other.join("Tres.md").exists());
    assert_eq!(shelf.list().pages.as_array().unwrap().len(), 1);
}

#[test]
fn la_lista_ensena_lo_que_cambia_y_deja_fuera_lo_que_no_es_una_nota() {
    let (place, mut shelf) = Place::new("lista");
    for (name, text) in [("vieja.md", "Vieja"), ("sin palabras.MD", "![](a.png)"), ("otra.txt", "no"), (".oculta.md", "no"), ("~$a.md.tmp", "no")] {
        place.put(name, text);
    }
    fs::create_dir(place.at("carpeta.md")).unwrap();
    let old = File::options().write(true).open(place.at("vieja.md")).unwrap();
    old.set_modified(SystemTime::now() - Duration::from_secs(3600)).unwrap();
    drop(old);
    let titles = |shelf: &mut Shelf| shelf.list().pages.as_array().unwrap().iter().map(|page| page["title"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    assert_eq!(titles(&mut shelf), ["sin palabras", "Vieja"]);
    place.put("vieja.md", "Ya no tan vieja");
    assert_eq!(titles(&mut shelf), ["Ya no tan vieja", "sin palabras"]);
    let version = |shelf: &mut Shelf| shelf.list().pages[0]["version"].clone();
    let before = version(&mut shelf);
    assert_eq!(open(&mut shelf, "vieja.md")["version"], before, "la misma que al abrirla");
}
