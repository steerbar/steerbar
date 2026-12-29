//! Con programas de verdad: el propio programa de pruebas, abierto otra vez, hace de plugin.

use std::io::{BufRead, Write};
use std::time::{Duration, Instant};

use super::*;
use crate::Shell;
use crate::voice::Voice;
use crate::web::App;

/// Hace de plugin. Solo cuando lo abre otra prueba, que le dice cómo portarse.
#[test]
#[ignore = "lo abren las demás pruebas"]
fn plugin_de_mentira() {
    let is = |what: &str| std::env::args().any(|arg| arg == what);
    let say = |news: Value| {
        println!("{news}");
        std::io::stdout().flush().unwrap();
    };
    if is("se-cae") {
        eprintln!("Error: me falta una pieza");
        std::process::exit(3);
    }
    if is("terco") {
        // Ni escucha ni termina cuando se le pide
        loop {
            say(json!({ "type": "session", "id": "1", "set": { "status": "busy" } }));
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    if !is("eco") && !is("oye") && !is("idiomas") {
        return;
    }
    for (count, line) in std::io::stdin().lock().lines().map_while(Result::ok).enumerate() {
        let news: Value = serde_json::from_str(&line).unwrap();
        match news["type"].as_str().unwrap() {
            // Qué línea es, qué dice, y quién la ha leído: si lo cerraran y lo volvieran a abrir, sería otro
            "hello" | "language" if is("idiomas") => {
                say(json!({ "type": "session", "id": "1", "set": { "title": format!("{} {} {}", count + 1, news["type"].as_str().unwrap(), news["language"].as_str().unwrap()), "model": std::process::id().to_string() } }));
            }
            "message" if is("idiomas") => std::process::exit(3),
            "hello" if is("eco") => {
                say(json!({ "type": "session", "id": "1", "set": { "app": "claude", "name": "Primera", "status": "busy" }, "said": format!("api {}", news["api"]) }));
                say(json!({ "type": "ask", "session": "1", "id": "p1", "request": { "kind": "permission", "tool": "Bash", "input": { "command": "ls" } } }));
            }
            "message" => {
                say(json!({ "type": "result", "session": news["session"], "id": news["id"], "status": "delivered" }));
                say(json!({ "type": "session", "id": "1", "set": { "status": "idle" }, "said": format!("Me has dicho: {}", news["text"].as_str().unwrap()) }));
            }
            "answer" => {
                say(json!({ "type": "session", "id": "1", "set": { "title": news["answer"]["action"] } }));
                say(json!({ "type": "closed", "id": news["request"], "by": "steerbar" }));
            }
            "now" | "session" => say(json!({ "type": "session", "id": "oído", "set": { "title": line } })),
            _ => {}
        }
    }
}

struct Place {
    hub: Arc<Hub>,
    home: PathBuf,
    addons: Arc<Addons>,
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = self.addons.wish(&wish("off", "eco"));
        let _ = fs::remove_dir_all(&self.home);
    }
}

fn wish(action: &str, id: &str) -> Wish {
    Wish { action: action.into(), id: id.into(), print: None }
}

fn manifest(how: &str) -> Value {
    let me = std::env::current_exe().unwrap();
    json!({
        "api": 1, "id": "eco", "name": "Eco", "listens": how == "oye", "agent": { "color": "#c098ff", "can": ["write", "ask"] },
        "run": [me, "addons::tests::plugin_de_mentira", how, "--exact", "--ignored", "--nocapture"],
    })
}

/// Un sitio limpio con un plugin que se porta así
fn place(name: &str, how: &str) -> Place {
    let home = std::env::temp_dir().join(format!("steerbar-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(home.join("plugins/eco")).unwrap();
    fs::write(home.join("plugins/eco/steerbar.json"), manifest(how).to_string()).unwrap();
    let hub: Arc<Hub> = Arc::default();
    let addons = Addons::new(hub.clone(), home.clone());
    addons.start();
    Place { hub, home, addons }
}

impl Place {
    fn one(&self) -> Value {
        self.addons.state()["all"][0].clone()
    }

    fn session(&self, id: &str) -> Value {
        self.hub.watch().0["sessions"].as_array().unwrap().iter().find(|s| s["id"] == id).cloned().unwrap_or_default()
    }

    fn until(&self, what: &str, done: impl Fn(&Self) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(start.elapsed() < Duration::from_secs(20), "no ha pasado: {what}\n{:#}\n{:#}", self.addons.state(), self.hub.watch().0);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn uno_nuevo_sale_apagado_y_no_se_abre() {
    let p = place("nuevo", "eco");
    assert_eq!((&p.one()["name"], &p.one()["state"], &p.one()["on"]), (&json!("Eco"), &json!("off"), &json!(false)));
    assert_eq!(p.addons.state()["agents"], json!([]));
    std::thread::sleep(Duration::from_millis(100));
    assert!(!p.home.join("plugins-datos").exists(), "ni se ha preparado para abrirlo");
}

#[test]
fn encendido_habla_con_la_tarjeta_y_al_apagarlo_no_queda_nada() {
    let p = place("eco", "eco");
    p.addons.wish(&wish("on", "eco")).unwrap();
    p.until("cuenta su conversación", |p| p.session("eco:1")["text"]["add"] == "api 1");
    let s = p.session("eco:1");
    assert_eq!((&s["set"]["app"], &s["set"]["name"], &s["set"]["turn"]["end"]), (&json!("eco"), &json!("Primera"), &json!(0)), "dice que es Claude, y no");
    let print = p.one()["print"].clone();
    assert!(print.as_str().is_some_and(|print| !print.is_empty()));
    assert_eq!(p.addons.state()["agents"], json!([{ "id": "eco", "name": "Eco", "color": "#c098ff", "icon": "", "can": ["write", "ask"], "print": print }]));

    p.until("pide permiso", |p| p.hub.watch().0["requests"][0]["id"] == "eco:p1");
    assert_eq!(p.hub.watch().0["requests"][0]["app"], "eco");
    p.hub.answer("eco:p1", json!({ "action": "once" })).unwrap();
    p.until("recoge la respuesta", |p| p.session("eco:1")["set"]["title"] == "once" && p.hub.watch().0["requests"] == json!([]));

    p.hub.send("eco:1", "m1", "hola").unwrap();
    p.until("contesta y termina", |p| p.session("eco:1")["set"]["final"]["text"] == "Me has dicho: hola");
    assert!(p.hub.start("eco".into(), "n".into(), "nueva".into()).is_err(), "no ha dicho que sepa empezarlas");
    assert_eq!(p.one()["state"], "on");

    p.addons.wish(&wish("off", "eco")).unwrap();
    assert_eq!(p.hub.watch().0["sessions"], json!([]));
    assert_eq!((&p.one()["on"], &p.addons.state()["agents"]), (&json!(false), &json!([])));
}

#[test]
fn si_su_carpeta_cambia_hay_que_volver_a_darlo_por_bueno() {
    let p = place("cambia", "eco");
    p.addons.wish(&wish("on", "eco")).unwrap();
    p.until("está en marcha", |p| p.one()["state"] == "on");
    assert_eq!(p.one()["changed"], false);

    fs::write(p.home.join("plugins/eco/nuevo.txt"), "algo").unwrap();
    p.addons.wish(&wish("list", "")).unwrap();
    assert_eq!((&p.one()["changed"], &p.one()["state"]), (&json!(true), &json!("on")), "el que está abierto sigue");

    // Y la próxima vez que se abra Steerbar, no se abre solo
    let next = Addons::new(Arc::default(), p.home.clone());
    next.start();
    let one = next.state()["all"][0].clone();
    assert_eq!((&one["on"], &one["changed"], &one["state"]), (&json!(true), &json!(true), &json!("off")));

    p.addons.wish(&wish("on", "eco")).unwrap();
    p.until("vuelve con lo nuevo", |p| p.one()["state"] == "on");
    assert_eq!(p.one()["changed"], false);
}

#[test]
fn se_enciende_lo_que_se_ha_visto_y_no_otra_cosa() {
    let p = place("visto", "eco");
    let seen = Wish { print: p.one()["print"].as_str().map(str::to_owned), ..wish("on", "eco") };
    fs::write(p.home.join("plugins/eco/nuevo.txt"), "algo").unwrap();
    assert!(p.addons.wish(&seen).unwrap_err().contains("ha cambiado"));
    assert_eq!((&p.one()["on"], &p.one()["state"]), (&json!(false), &json!("off")));
    let seen = Wish { print: p.one()["print"].as_str().map(str::to_owned), ..wish("on", "eco") };
    p.addons.wish(&seen).unwrap();
    p.until("ahora sí", |p| p.one()["state"] == "on");
}

#[test]
fn si_cambia_mientras_se_vuelve_a_abrir_ya_no_se_abre() {
    let p = place("cambia-al-caer", "se-cae");
    let folder = p.home.join("plugins/eco");
    p.addons.wish(&wish("on", "eco")).unwrap();
    p.until("se ha caído", |p| p.one()["state"] == "again");
    fs::write(folder.join("nuevo.txt"), "algo").unwrap();
    p.until("lo deja", |p| p.one()["state"] == "broken");
    assert!(p.one()["problem"].as_str().unwrap().contains("ha cambiado"), "{}", p.one());
}

#[test]
fn los_encendidos_con_la_huella_de_antes_siguen_encendidos() {
    let p = place("huella-vieja", "eco");
    let old = manifest::quick_print_of(&p.home.join("plugins/eco")).unwrap();
    fs::write(p.home.join(FILE), json!({ "on": { "eco": old } }).to_string()).unwrap();
    p.addons.start();
    p.until("se abre solo", |p| p.session("eco:1")["online"] == true);
    assert_eq!(p.one()["changed"], false);
}

#[test]
fn quien_lo_instala_puede_dejarlo_encendido() {
    let p = place("instalado", "eco");
    fs::write(p.home.join(FILE), json!({ "on": { "eco": "", "otro": "" } }).to_string()).unwrap();
    p.addons.start();
    p.until("se abre solo", |p| p.session("eco:1")["online"] == true);
    let saved: Saved = serde_json::from_slice(&fs::read(p.home.join(FILE)).unwrap()).unwrap();
    assert!(!saved.on["eco"].is_empty(), "y apunta cómo era");
    assert!(saved.on["otro"].is_empty(), "el que aún no está se queda esperando");
}

#[test]
fn si_se_cae_se_reintenta_y_al_final_se_dice_por_que() {
    let p = place("cae", "se-cae");
    p.addons.wish(&wish("on", "eco")).unwrap();
    p.until("lo deja", |p| p.one()["state"] == "broken");
    assert!(p.one()["problem"].as_str().unwrap().contains("me falta una pieza"), "{}", p.one());
    let log = fs::read_to_string(p.home.join("plugins-datos/eco/registro.txt")).unwrap();
    assert_eq!(log.matches("me falta una pieza").count(), 5, "la primera y cuatro más");
}

#[test]
fn si_falta_su_programa_se_dice_a_la_primera() {
    let p = place("falta", "eco");
    let mut m = manifest("eco");
    m["run"] = json!(["un-programa-que-no-existe"]);
    fs::write(p.home.join("plugins/eco/steerbar.json"), m.to_string()).unwrap();
    p.addons.wish(&wish("on", "eco")).unwrap();
    p.until("lo dice", |p| p.one()["state"] == "broken");
    assert!(p.one()["problem"].as_str().unwrap().contains("un-programa-que-no-existe"));
}

#[test]
fn uno_que_no_hace_caso_se_cierra_igual() {
    let p = place("terco", "terco");
    p.addons.wish(&wish("on", "eco")).unwrap();
    p.until("está en marcha", |p| p.session("eco:1")["online"] == true);
    let start = Instant::now();
    p.addons.wish(&wish("off", "eco")).unwrap();
    assert!(start.elapsed() < Duration::from_secs(5), "ha tardado {:?}", start.elapsed());
    assert_eq!(p.hub.watch().0["sessions"], json!([]));
}

#[test]
fn quien_escucha_oye_a_los_demas_y_no_a_si_mismo() {
    let p = place("oye", "oye");
    let news = |name: &str| json!({ "app": "claude", "name": name }).as_object().unwrap().clone();
    p.hub.update("s1", news("antes"), None);
    p.addons.wish(&wish("on", "eco")).unwrap();
    let heard = |p: &Place| p.session("eco:oído")["set"]["title"].as_str().unwrap_or_default().to_owned();
    p.until("oye lo que ya había", |p| heard(p).contains("antes"));
    p.hub.update("s1", news("después"), None);
    p.until("oye lo nuevo", |p| heard(p).contains("después"));
    std::thread::sleep(Duration::from_millis(100));
    assert!(!heard(&p).contains("eco:"), "se ha oído a sí mismo: {}", heard(&p));
}

#[test]
fn cada_plugin_sabe_en_que_idioma_esta_la_tarjeta_aunque_cambie() {
    let p = place("idiomas", "idiomas");
    let heard = |p: &Place| p.session("eco:1")["set"]["title"].as_str().unwrap_or_default().to_owned();
    let who = |p: &Place| p.session("eco:1")["set"]["model"].clone();
    p.addons.set_language("en");
    p.addons.wish(&wish("on", "eco")).unwrap();
    p.until("va en el saludo", |p| heard(p) == "1 hello en");
    let first = who(&p);

    p.addons.set_language("en");
    p.addons.set_language("es");
    p.until("se entera del cambio, y solo de los cambios", |p| heard(p) == "2 language es");
    assert_eq!(who(&p), first, "es el mismo programa: no se ha cerrado");

    // Se cae: al volver a abrirse, el saludo lleva el de ahora
    p.hub.send("eco:1", "m1", "cáete").unwrap();
    p.until("vuelve en el de ahora", |p| heard(p) == "1 hello es");
    assert_ne!(who(&p), first);
}

#[test]
fn el_idioma_lo_dice_la_ventana_al_dar_o_guardar_las_preferencias() {
    let p = place("ventana", "idiomas");
    // Contesta como la de verdad: lo guardado, y el idioma ya decidido
    let shell: Shell = Box::new(|order| match (order["action"].as_str(), order["value"]["language"].as_str()) {
        (Some("preferences"), None | Some("auto")) => Ok(json!({ "value": order["value"], "systemLanguage": "en", "language": "en" })),
        (Some("preferences"), Some(chosen)) => Ok(json!({ "value": order["value"], "systemLanguage": "en", "language": chosen })),
        _ => Ok(json!({})),
    });
    let app = App { hub: p.hub.clone(), addons: p.addons.clone(), voice: Voice::new(|_| {}), port: 0, plugin_token: String::new(), ui_token: String::new(), shell: Some(shell), screen: Mutex::default(), scores: Mutex::default(), owners: Mutex::default() };
    let now = || p.addons.language.lock().unwrap().clone();
    assert_eq!(now(), "es", "sin ventana, la tarjeta sale en español");
    for (order, language) in [
        (json!({ "action": "preferences" }), "en"),
        (json!({ "action": "preferences", "value": { "language": "es" } }), "es"),
        (json!({ "action": "where" }), "es"),
        (json!({ "action": "preferences", "value": { "language": "auto" } }), "en"),
    ] {
        assert!(app.order(order.clone()).unwrap().is_ok());
        assert_eq!(now(), language, "{order}");
    }
}

#[test]
fn dos_con_el_mismo_nombre_no_se_pisan_y_uno_roto_no_estorba() {
    let p = place("dos", "eco");
    for (name, file) in [("eco-2", manifest("eco").to_string()), ("roto", "{".to_owned()), (".a-medias", "{".to_owned())] {
        fs::create_dir_all(p.home.join("plugins").join(name)).unwrap();
        fs::write(p.home.join("plugins").join(name).join("steerbar.json"), file).unwrap();
    }
    p.addons.wish(&wish("list", "")).unwrap();
    let all = p.addons.state()["all"].as_array().unwrap().iter().map(|a| (a["name"].as_str().unwrap().to_owned(), a["state"].as_str().unwrap().to_owned())).collect::<Vec<_>>();
    assert_eq!(all, [("eco-2", "wrong"), ("roto", "wrong"), ("Eco", "off")].map(|(a, b)| (a.to_owned(), b.to_owned())));
    assert!(p.addons.wish(&wish("on", ".roto")).is_err());
}

#[test]
fn removing_it_takes_its_folder_its_data_and_its_theme() {
    let place = place("quitar", "eco");
    fs::write(place.home.join("plugins/eco/tema.json"), json!({ "id": "noche", "name": "Noche", "all": {} }).to_string()).unwrap();
    let mut with = manifest("eco");
    with["skins"] = json!(["tema.json"]);
    fs::write(place.home.join("plugins/eco/steerbar.json"), with.to_string()).unwrap();
    place.addons.start();
    place.addons.wish(&wish("on", "eco")).unwrap();
    place.until("se abra", |p| p.one()["state"] == "on");
    place.addons.wish(&wish("skin", "eco/noche")).unwrap();
    assert!(place.home.join("plugins-datos/eco").is_dir());

    let state = place.addons.wish(&wish("remove", "eco")).unwrap();
    assert_eq!((state["all"].clone(), state["agents"].clone(), state["chosen"].clone()), (json!([]), json!([]), json!("")));
    assert!(!place.home.join("plugins/eco").exists() && !place.home.join("plugins-datos/eco").exists());
    assert_eq!(place.hub.watch().0["sessions"], json!([]), "nothing it reported is left");
    let saved: Value = serde_json::from_slice(&fs::read(place.home.join(FILE)).unwrap()).unwrap();
    assert_eq!(saved, json!({ "on": {}, "skin": "" }));
    assert!(place.addons.wish(&wish("remove", "eco")).is_err(), "it's no longer there");
}

/// People developing one usually have a link there pointing to where they work
#[cfg(windows)]
#[test]
fn removing_a_link_to_another_folder_removes_only_the_link() {
    let place = place("acceso", "eco");
    let (here, work) = (place.home.join("plugins").join("eco"), place.home.join("trabajo"));
    fs::rename(&here, &work).unwrap();
    assert!(std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&here).arg(&work).output().unwrap().status.success());
    place.addons.start();
    assert_eq!(place.addons.wish(&wish("remove", "eco")).unwrap()["all"], json!([]));
    assert!(!here.exists() && work.join("steerbar.json").is_file());
}

#[test]
fn una_apariencia_se_elige_y_se_recuerda() {
    let p = place("apariencia", "eco");
    let folder = p.home.join("plugins/ropa");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("steerbar.json"), json!({ "api": 1, "id": "ropa", "name": "Ropa", "skins": ["verano.json"] }).to_string()).unwrap();
    fs::write(folder.join("verano.json"), json!({ "id": "verano", "name": "Verano", "values": { "corner": 12 } }).to_string()).unwrap();
    assert!(p.addons.wish(&wish("skin", "ropa/invierno")).is_err());
    let state = p.addons.wish(&wish("skin", "ropa/verano")).unwrap();
    assert_eq!((&state["skin"]["plugin"], &state["skin"]["rest"]["corner"], &state["chosen"]), (&json!("ropa"), &json!("12px"), &json!("ropa/verano")));
    let next = Addons::new(Arc::default(), p.home.clone());
    next.start();
    assert_eq!(next.state()["skin"]["id"], "verano");
    assert_eq!(p.addons.wish(&wish("skin", "")).unwrap()["skin"], Value::Null);
}
