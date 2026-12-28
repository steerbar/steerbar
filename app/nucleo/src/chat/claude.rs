//! De las cajas que enseña la ventana de Claude a sus conversaciones: el chat normal, el hilo de un
//! proyecto, su chat o una sesión que corre en la nube. Puede enseñar varias a la vez, cada una con sus mensajes
//! y su cuadro de escribir.

use super::subject;
use super::page::{BUTTON, DOCUMENT, LIST, LIST_ITEM, Node, Page, STATUS, STOP, Spot, TEXT, TOOLBAR, Task, View, flow, is_composer, spot};

/// Cómo dice que una tarea está hecha o en marcha. Claude habla tu idioma.
const DONE: &[&str] = &["done", "complete", "hech", "completad", "terminad", "list"];
const DOING: &[&str] = &["progress", "curso", "marcha", "working"];
/// Cómo acaba el botón de lo que hace ahora una sesión de Code: «Compilar running»
const RUNNING: &[&str] = &["running", "en ejecución", "ejecutándose"];
/// Debajo del cuadro, una sesión de Code dice dónde corre: «Environment: Local»
const PLACE: &[&str] = &["environment", "entorno"];

pub fn view(window: &Node) -> View {
    let Some(web) = window.find(&|n| n.kind == DOCUMENT && !n.children.is_empty()) else { return View::Dark };
    let mut panes = Vec::new();
    split(web, "", &mut panes);
    if panes.is_empty() {
        let Some(composer) = web.find(&is_composer) else { return View::Other };
        return View::Blank(Page { buttons: buttons(web, web, composer), draft: composer.value.trim().to_owned(), ..Page::default() });
    }
    let name = subject(&window.name, "Claude");
    // En el chat normal la región que lo envuelve es el panel entero: el título es el de la ventana
    let chat = web.value.contains("claude.ai/chat/");
    View::Talks(panes.into_iter().map(|(title, pane)| {
        if chat {
            Page { chat, ..read(web, pane, if name.is_empty() { "Claude" } else { name }, "") }
        } else {
            let title = if title.is_empty() { name } else { title };
            read(web, pane, title, if name == title { "" } else { name })
        }
    }).collect())
}

/// Los trozos más pequeños de la ventana que tienen unos mensajes y su cuadro de escribir
fn split<'a>(node: &'a Node, title: &'a str, found: &mut Vec<(&'a str, &'a Node)>) {
    // El panel que lo envuelve todo se llama «Primary pane», en el idioma de Claude: eso no es un título
    let title = if node.aria == "region" && !node.name.is_empty() && !node.class.contains("dframe-pane") { &node.name } else { title };
    let before = found.len();
    node.children.iter().for_each(|child| split(child, title, found));
    if found.len() == before && node.find(&is_feed).is_some() && node.find(&is_composer).is_some() {
        found.push((title, node));
    }
}

/// El botón de empezar una conversación: el primero de su barra
pub fn fresh(window: &Node) -> Option<Spot> {
    let web = window.find(&|n| n.kind == DOCUMENT && !n.children.is_empty())?;
    Some(spot(web, web.find(&|n| n.kind == BUTTON && n.class.contains(ROW))?, ROW))
}

const ROW: &str = "sb-row-main";

/// Lo gastado de los límites de la cuenta. Lo dice un botón que hay debajo del cuadro de escribir, casi
/// siempre solo del que esté más cerca de acabarse: «Usage: Weekly · all models: 88%, Resets Mon…».
pub fn usage(window: &Node) -> Vec<(&'static str, f64)> {
    let mut boxes = Vec::new();
    window.list(&mut boxes);
    let names = boxes.into_iter().filter(|n| n.kind == BUTTON).map(|n| n.name.to_lowercase());
    names.filter(|name| ["usage", "uso"].iter().any(|word| name.starts_with(word))).map(|name| limits(&name)).find(|limits| !limits.is_empty()).unwrap_or_default()
}

fn limits(name: &str) -> Vec<(&'static str, f64)> {
    let mut parts: Vec<&str> = name.split('%').collect();
    parts.pop();
    let mut found: Vec<(&'static str, f64)> = Vec::new();
    for part in parts {
        let part = part.trim_end();
        let words = part.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
        let Ok(percent) = part[words.len()..].parse() else { continue };
        let is = |known: &[&str]| known.iter().any(|word| words.contains(word));
        // Cada uno dice de qué plazo es antes de su número
        let kind = if is(&["week", "seman", "7-day", "7 d"]) { "seven_day" } else if is(&["hour", "hora", "session", "sesión", "5h", "5 h"]) { "five_hour" } else { continue };
        if found.iter().all(|(known, _)| *known != kind) {
            found.push((kind, percent));
        }
    }
    found
}

/// Los que van después del cuadro de escribir
fn buttons(web: &Node, pane: &Node, composer: &Node) -> Vec<Spot> {
    let mut boxes = Vec::new();
    pane.list(&mut boxes);
    boxes.into_iter().skip_while(|n| !std::ptr::eq(*n, composer)).filter(|n| n.kind == BUTTON && !n.name.is_empty()).map(|n| spot(web, n, "")).collect()
}

fn is_feed(node: &Node) -> bool {
    node.aria == "feed"
}

fn read(web: &Node, pane: &Node, title: &str, project: &str) -> Page {
    let feed = pane.find(&is_feed).expect("se ha elegido porque la tiene");
    let composer = pane.find(&is_composer).expect("se ha elegido porque lo tiene");
    let buttons = buttons(web, pane, composer);
    let model = pane.find(&|n| n.kind == BUTTON && n.id.starts_with("base-ui") && buttons.iter().any(|b| b.name == n.name));
    let draft = composer.value.trim().to_owned();

    let articles: Vec<&Node> = feed.children.iter().filter(|n| n.aria == "article").collect();
    let (mut mine, mut said) = (Vec::new(), None);
    for (own, text) in articles.iter().filter_map(|n| message(n)) {
        if own {
            mine.push(text);
            said = None;
        } else {
            said = Some(text);
        }
    }
    Page {
        title: title.to_owned(),
        project: project.to_owned(),
        model: model.map(|b| b.children.iter().find(|c| c.kind == TEXT).map_or_else(|| b.name.split_once(": ").map_or("", |(_, name)| name), |c| &c.name).to_owned()).unwrap_or_default(),
        // En el chat normal el botón puede llevar algo más, como «Stop response»
        busy: buttons.iter().any(|b| {
            let name = b.name.to_lowercase();
            STOP.iter().any(|stop| name == *stop || (web.value.contains("claude.ai/chat/") && name.starts_with(&format!("{stop} "))))
        }),
        local: buttons.iter().any(|b| b.name.to_lowercase().split_once(": ").is_some_and(|(what, place)| PLACE.contains(&what) && place.starts_with("local"))),
        codex: false,
        folded: false,
        buttons,
        mine,
        // Cada mensaje va por su cuenta: solo interesa el último
        said: said.into_iter().collect(),
        draft,
        composer: spot(web, composer, "").nth,
        doing: doing(feed).unwrap_or_default().to_owned(),
        // En un hilo es un mensaje más; en una sesión de Code va suelta, debajo del último
        plan: feed.children.iter().rev().find_map(plan),
        chat: false,
    }
}

/// Lo que hace ahora, que lo dice la última línea de estado. En una sesión de Code, lo que ya hizo también
/// tiene la suya, con un botón: el de la que está en marcha dice algo más.
fn doing(feed: &Node) -> Option<&str> {
    fn words(part: &Node) -> Option<&str> {
        part.find(&|n| n.kind == TEXT && n.children.is_empty() && !n.name.trim().is_empty()).map(|n| n.name.trim())
    }
    let mut boxes = Vec::new();
    feed.list(&mut boxes);
    let row = boxes.into_iter().rfind(|n| n.class.contains("group/status"))?;
    if row.find(&|n| n.class.contains("cds-row")).is_none() {
        return words(row);
    }
    // Al rato lo repite, ya sin ese algo más, para los lectores de pantalla: así vale en cualquier idioma
    let state = row.find(&|n| n.kind == STATUS).and_then(words);
    let mut inside = Vec::new();
    row.list(&mut inside);
    inside.iter().filter(|n| n.kind == BUTTON).map(|n| n.name.trim()).find_map(|name| match state {
        Some(text) => (name.len() > text.len() && name.starts_with(text)).then_some(text),
        None => RUNNING.iter().find_map(|word| name.strip_suffix(word)).map(str::trim),
    })
}

/// Si es tuyo, y lo que dice. Empieza con un título que solo leen los lectores de pantalla, como
/// «Claude responded: …», y acaba con la hora.
fn message(article: &Node) -> Option<(bool, String)> {
    let start = article.children.iter().position(|n| n.is_heading() && n.class.contains("sr-only"))?;
    let boxes = &article.children[start + 1..];
    let end = boxes.iter().position(|n| n.aria == "time" || n.kind == TOOLBAR).unwrap_or(boxes.len());
    let text = flow(&boxes[..end].iter().collect::<Vec<_>>());
    (!text.is_empty()).then(|| (!article.children[start].name.starts_with("Claude"), text))
}

/// La lista de tareas. Cada una se llama «Done» o «In progress» y, pegado, lo que dice.
fn plan(part: &Node) -> Option<(Vec<Task>, usize)> {
    let list = part.find(&|n| n.kind == LIST)?;
    let tasks: Option<Vec<Task>> = list.children.iter().filter(|n| n.kind == LIST_ITEM).map(|item| {
        // Lo que empieza con código tiene una caja sin nombre: es una lista cualquiera
        let text = item.children.first().map(|n| &n.name).filter(|text| !text.trim().is_empty())?;
        let state = item.name.strip_suffix(&**text).filter(|state| !state.is_empty())?.trim().to_lowercase();
        let is = |words: &[&str]| words.iter().any(|word| state.contains(word));
        // «Not done» también lleva «done»
        let status = if is(DOING) { "in_progress" } else if state.contains(' ') || !is(DONE) { "pending" } else { "completed" };
        Some(Task { text: text.clone(), status })
    }).collect();
    let more = part.find(&|n| n.kind == BUTTON && n.name.contains(|c: char| c.is_ascii_digit())).and_then(|b| b.name.split_whitespace().find_map(|word| word.parse().ok()));
    tasks.filter(|tasks| !tasks.is_empty()).map(|tasks| (tasks, more.unwrap_or(0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::page::tests::{named, text};

    const GROUP: i32 = 50026;

    fn article(who: &str, boxes: Vec<Node>) -> Node {
        let mut all = vec![named(BUTTON, "button", "", "Steerbar Working", vec![]), named(TEXT, "heading", "sr-only select-none", who, vec![])];
        all.extend(boxes);
        all.extend([named(TEXT, "time", "truncate", "", vec![text("7:22 PM", 0, 1)]), text("Wednesday, December 23, 2026 at 7:22 PM", 0, 1), named(TOOLBAR, "toolbar", "", "Message actions", vec![named(BUTTON, "button", "", "Copy", vec![])])]);
        named(GROUP, "article", "relative", "Message 12", all)
    }

    fn pane(title: &str, mut feed: Vec<Node>, button: &str, draft: &str) -> Node {
        if button == "Stop" {
            feed.push(named(GROUP, "group", "group/status flex", "", vec![named(GROUP, "group", "", "", vec![text("Compilar la versión", 0, 1), text("8:47 PM", 0, 1)])]));
        }
        let mut composer = named(50004, "textbox", "tiptap ProseMirror", "Write your reply to Claude", vec![]);
        composer.value = format!("{draft}\n");
        let mut model = named(BUTTON, "button", "", "Model: Opus 5.6 Max", vec![text("Opus 5.6", 0, 1), text("Max", 0, 1)]);
        model.id = "base-ui-_r_1_".into();
        let below = [composer, named(BUTTON, "button", "", "Add", vec![]), named(BUTTON, "button", "", button, vec![]), model];
        named(GROUP, "region", "", title, vec![named(BUTTON, "button", "", "Back", vec![]), named(GROUP, "tabpanel", "", "", [vec![named(GROUP, "feed", "", "Thread messages", feed)], below.into()].concat())])
    }

    fn window(panes: Vec<Node>) -> Node {
        let web = named(DOCUMENT, "document", "", "steerbar - Claude Code", vec![named(GROUP, "main", "", "", vec![named(GROUP, "region", "", "steerbar chat", panes)])]);
        named(50032, "", "Chrome_WidgetWin_1", "steerbar — Claude", vec![named(DOCUMENT, "document", "WebView", "", vec![]), web])
    }

    #[test]
    fn el_uso_de_la_cuenta() {
        assert_eq!(limits("usage: weekly · all models: 88%, resets mon 3:00 am, compacts automatically"), [("seven_day", 88.0)]);
        assert_eq!(limits("usage: 5-hour limit 88%, weekly limit 41.5%"), [("five_hour", 88.0), ("seven_day", 41.5)]);
        assert_eq!(limits("uso: sesión de 5 horas 7 %, semana 100 %"), [("five_hour", 7.0), ("seven_day", 100.0)]);
        assert_eq!(limits("usage: context 30%"), []);
        let ring = |name: &str| named(BUTTON, "button", "", name, vec![]);
        assert_eq!(usage(&window(vec![ring("Usage: loading"), ring("Usage: 5-hour 3%")])), [("five_hour", 3.0)]);
    }

    #[test]
    fn el_chat_normal() {
        let feed = vec![article("You said: hola", vec![text("hola", 0, 1)]), article("Claude responded: Hola", vec![text("¡Hola!", 0, 1)])];
        let mut tree = window(vec![pane("Primary pane", feed, "Stop response", "")]);
        tree.name = "Receta de pan — Claude".into();
        tree.children[1].value = "https://claude.ai/chat/6a4b".into();
        let View::Talks(pages) = view(&tree) else { panic!() };
        let page = &pages[0];
        assert_eq!((&*page.title, &*page.project, page.chat, page.busy, &page.said[..]), ("Receta de pan", "", true, true, &["¡Hola!".to_owned()][..]));
    }

    #[test]
    fn una_sesion_de_code_se_llama_como_su_ventana() {
        let mut session = pane("Primary pane", vec![article("Claude responded: Hola", vec![text("¡Hola!", 0, 1)])], "Stop response", "");
        session.class = "dframe-pane dframe-pane-primary min-w-0".into();
        let web = named(DOCUMENT, "document", "", "Claude", vec![named(GROUP, "main", "", "", vec![session])]);
        let View::Talks(pages) = view(&named(50032, "", "", "Subir el salto — Claude", vec![web])) else { panic!() };
        assert_eq!((&*pages[0].title, &*pages[0].project), ("Subir el salto", ""));
    }

    /// Una sesión de Code que ya estaba abierta al conectar Steerbar, con las cajas que enseña la de verdad
    fn code(now: &str, says: &str, plan: &[(&str, &str)], place: &str) -> Page {
        let row = |button: &str, says: &str| named(GROUP, "group", "contents", "", vec![named(GROUP, "group", "group/status flex", "", vec![
            named(GROUP, "group", "cds-row-line", "", vec![named(BUTTON, "button", "", "Terminal", vec![]), named(BUTTON, "button", "cds-row-control", button, vec![]), text("+2", 0, 1)]),
            named(STATUS, "status", "sr-only", "", if says.is_empty() { vec![] } else { vec![text(says, 0, 1)] }),
        ])]);
        let bullets = named(LIST, "list", "", "", vec![named(LIST_ITEM, "listitem", "", "hud.js: la tarjeta", vec![named(TEXT, "code", "", "", vec![text("hud.js", 0, 1)]), text(": la tarjeta", 0, 1)])]);
        let mut feed = vec![article("You said: arréglalo", vec![text("arréglalo", 0, 1)]), row("Ran 2 commands", "Ran 2 commands"), text("Voy con ello.", 0, 1), bullets, row("Leer hud.js", "")];
        if !plan.is_empty() {
            let items = plan.iter().map(|(state, name)| named(LIST_ITEM, "listitem", "flex", &format!("{state}{name}"), vec![text(name, 0, 1)])).collect();
            feed.push(named(GROUP, "group", "contents", "", vec![text("Lo miro y lo arreglo.", 0, 1), named(LIST, "list", "select-text", "", items)]));
        }
        if !now.is_empty() {
            feed.push(row(now, says));
        }
        // Con «Stop», `pane` pondría además la fila de un hilo
        let mut session = pane("Primary pane", feed, if now.is_empty() { "Dictate" } else { "Detener" }, "");
        session.class = "dframe-pane dframe-pane-primary".into();
        session.children[1].children.push(named(BUTTON, "button", "", place, vec![]));
        let web = named(DOCUMENT, "document", "", "Claude", vec![named(GROUP, "main", "", "", vec![session])]);
        let View::Talks(mut pages) = view(&named(50032, "", "", "Subir el salto — Claude", vec![web])) else { panic!() };
        pages.remove(0)
    }

    #[test]
    fn una_sesion_de_code_que_ya_estaba_abierta_ensena_su_plan() {
        let plan = [("Done", "Leer el código"), ("In progress", "Subir el salto"), ("Not done", "Probarlo")];
        let page = code("Pasar las pruebas activas", "Pasar las pruebas", &plan, "Environment: Local");
        let (tasks, more) = page.plan.clone().unwrap();
        assert_eq!((tasks.iter().map(|t| (&*t.text, t.status)).collect::<Vec<_>>(), more), (vec![("Leer el código", "completed"), ("Subir el salto", "in_progress"), ("Probarlo", "pending")], 0));
        assert_eq!((page.busy, page.local, &*page.doing), (true, true, "Pasar las pruebas"));

        // Al empezar todavía no lo repite
        assert_eq!(code("Pasar las pruebas running", "", &plan, "Environment: Local").doing, "Pasar las pruebas");
        assert_eq!(code("Thinking running", "Thinking", &plan, "Environment: Local").doing, "Thinking");
        // Ya ha pasado las pruebas y está escribiendo
        assert_eq!(code("Pasar las pruebas", "Pasar las pruebas", &plan, "Environment: Local").doing, "");
        // Ha acabado: lo que dicen las líneas que quedan es de antes
        let page = code("", "", &[], "Entorno: Local");
        assert_eq!((page.busy, page.local, &*page.doing, page.plan), (false, true, "", None));
        assert!(!code("", "", &[], "Environment: Cloud").local);
    }

    #[test]
    fn un_hilo_y_el_chat_del_proyecto() {
        let item = |state: &str, name: &str| named(LIST_ITEM, "listitem", "grid", &format!("{state}{name}"), vec![text(name, 0, 1)]);
        let list = named(GROUP, "article", "", "Message 3", vec![named(LIST, "list", "select-text", "", vec![item("Done", "Compilar"), item("In progress", "Probar"), item("Not done", "Publicar")]), named(BUTTON, "button", "", "Show 4 more", vec![])]);
        let bullets = named(LIST, "list", "", "", vec![named(LIST_ITEM, "listitem", "", "Con Codex, funciona.", vec![text("Codex", 0, 1)]), named(LIST_ITEM, "listitem", "", "Y con Instant.", vec![])]);
        let feed = vec![
            article("You said: ¿cómo va?", vec![text("¿cómo va?", 0, 1)]),
            article("Claude responded: Bien", vec![text("Bien.", 0, 1), text("Falta poco:", 60, 1), bullets]),
            list,
            named(GROUP, "article", "", "Message 4", vec![text("Max effort", 0, 1)]),
        ];
        let chat = vec![article("Claude responded: Hola", vec![text("Hola", 0, 1)]), article("You said: sigue", vec![text("sigue", 0, 1)])];
        let View::Talks(pages) = view(&window(vec![named(GROUP, "group", "", "", pane("", chat, "Talk to Claude", "").children), pane("Construir Steerbar", feed.clone(), "Stop", "")])) else { panic!() };
        assert_eq!(pages.iter().map(|p| (&*p.title, &*p.project, p.busy, p.composer)).collect::<Vec<_>>(), [("steerbar chat", "steerbar", false, 0), ("Construir Steerbar", "steerbar", true, 1)]);
        assert_eq!((pages[0].mine.clone(), pages[0].said.len(), pages[0].plan.is_none()), (vec!["sigue".to_owned()], 0, true));
        let page = &pages[1];
        assert_eq!((&*page.model, &*page.doing, &page.mine[..], &page.said[..]), ("Opus 5.6", "Compilar la versión", &["¿cómo va?".to_owned()][..], &["Bien.\n\nFalta poco:\n\n- Con Codex, funciona.\n- Y con Instant.".to_owned()][..]));
        let (tasks, more) = page.plan.clone().unwrap();
        assert_eq!((tasks.iter().map(|t| (&*t.text, t.status)).collect::<Vec<_>>(), more), (vec![("Compilar", "completed"), ("Probar", "in_progress"), ("Publicar", "pending")], 4));
        // «Add» también está en el otro cuadro
        assert_eq!(page.buttons.iter().map(|b| (&*b.name, b.nth)).collect::<Vec<_>>(), [("Add", 1), ("Stop", 0), ("Model: Opus 5.6 Max", 1)]);

        let View::Talks(pages) = view(&window(vec![pane("Construir Steerbar", feed, "Send", "espera")])) else { panic!() };
        assert_eq!((pages[0].busy, &*pages[0].draft, &*pages[0].doing), (false, "espera", ""));
        assert_eq!(view(&window(vec![])), View::Other);
        assert_eq!(view(&named(50032, "", "", "steerbar — Claude", vec![named(DOCUMENT, "document", "", "", vec![])])), View::Dark);
    }
}
