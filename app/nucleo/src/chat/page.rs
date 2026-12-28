//! De las cajas que enseña la ventana de ChatGPT a la conversación: qué es tuyo, qué es suyo y si
//! está contestando.

use serde::Deserialize;

/// Los tipos de caja de Windows que interesan
pub const BUTTON: i32 = 50000;
pub const EDIT: i32 = 50004;
pub const LIST_ITEM: i32 = 50007;
pub const LIST: i32 = 50008;
pub const STATUS: i32 = 50017;
pub const TEXT: i32 = 50020;
pub const TOOLBAR: i32 = 50021;
pub const DOCUMENT: i32 = 50030;

/// Cómo se llama el botón de enviar mientras contesta. Cada aplicación habla tu idioma.
pub const STOP: &[&str] = &["detener", "stop", "parar", "interrumpir", "arrêter", "stoppen", "anhalten", "interrompi", "interromper", "aturar", "aturar-ho", "停止", "中止", "중지", "остановить"];

/// Una caja de la ventana, tal como la vería un lector de pantalla
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Node {
    pub kind: i32,
    pub id: String,
    pub class: String,
    pub aria: String,
    pub name: String,
    pub value: String,
    /// Izquierda, arriba, derecha y abajo, en puntos de la pantalla
    pub area: [i32; 4],
    pub children: Vec<Node>,
}

impl Node {
    /// La primera que cumple algo, empezando por arriba
    pub fn find(&self, fits: &impl Fn(&Node) -> bool) -> Option<&Node> {
        if fits(self) { Some(self) } else { self.children.iter().find_map(|child| child.find(fits)) }
    }

    /// Sin lo que haya en las páginas metidas dentro de la suya. Eso lo escribe cualquiera, y podría imitar una
    /// conversación con su cuadro de escribir.
    #[cfg_attr(not(all(windows, not(feature = "pretend"))), allow(dead_code))]
    pub fn alone(mut self) -> Self {
        fn cut(node: &mut Node, within: bool) {
            let page = node.kind == DOCUMENT;
            if page && within {
                node.name.clear();
                node.value.clear();
                return node.children.clear();
            }
            let within = within || page && node.value.contains("://");
            node.children.iter_mut().for_each(|child| cut(child, within));
        }
        cut(&mut self, false);
        self
    }

    pub fn count(&self) -> usize {
        1 + self.children.iter().map(Node::count).sum::<usize>()
    }

    pub fn is_heading(&self) -> bool {
        self.aria == "heading"
    }

    /// Todas, de arriba abajo
    pub fn list<'a>(&'a self, all: &mut Vec<&'a Node>) {
        all.push(self);
        self.children.iter().for_each(|child| child.list(all));
    }
}

/// Un botón o un cuadro de la ventana: su nombre, un trozo de su clase, y cuál es de los que
/// tienen los dos iguales
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Spot {
    pub name: String,
    pub class: &'static str,
    pub nth: usize,
}

/// Dónde está una caja, para encontrarla luego
pub fn spot(page: &Node, one: &Node, class: &'static str) -> Spot {
    let mut all = Vec::new();
    page.list(&mut all);
    let like = |n: &&&Node| n.kind == one.kind && if one.kind == BUTTON { n.name == one.name && n.class.contains(class) } else { is_composer(n) };
    let nth = all.iter().take_while(|n| !std::ptr::eq(**n, one)).filter(like).count();
    Spot { name: one.name.clone(), class, nth }
}

pub fn is_composer(node: &Node) -> bool {
    node.kind == EDIT && node.class.contains(COMPOSER)
}

/// Una tarea del plan
#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub text: String,
    pub status: &'static str,
}

/// Las que hacen falta para escribirle, por un trozo de su clase
pub const COMPOSER: &str = "ProseMirror";
const MAIN_BUTTON: &str = "size-token-button-composer";

/// Lo que se ve de una conversación
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Page {
    pub title: String,
    pub project: String,
    /// Es el chat normal de Claude, que se comporta como el de ChatGPT
    pub chat: bool,
    /// Es una sesión de Code de este ordenador, y no la sigue el plugin: ya estaba abierta al conectarlo
    pub local: bool,
    /// Es de Codex: va por pasos, y entre uno y otro va diciendo cosas
    pub codex: bool,
    /// Está encogida en una esquina, detrás de un archivo o de una web, y no enseña sus mensajes
    pub folded: bool,
    pub model: String,
    /// Está contestando
    pub busy: bool,
    /// Los botones del cuadro de escribir. Uno sirve para hablar, enviar o parar, según el momento.
    pub buttons: Vec<Spot>,
    /// Tus mensajes
    pub mine: Vec<String>,
    /// Lo que ha dicho desde el último tuyo
    pub said: Vec<String>,
    /// Lo que hay a medio escribir en su cuadro
    pub draft: String,
    /// Qué cuadro es el suyo, si hay varios
    pub composer: usize,
    /// Lo que está haciendo, si lo dice
    pub doing: String,
    /// Su plan, y las tareas que no se ven
    pub plan: Option<(Vec<Task>, usize)>,
}

/// Qué enseña la ventana
#[derive(Debug, PartialEq)]
pub enum View {
    Talks(Vec<Page>),
    /// Una de Codex. Las que corren en este ordenador se siguen por sus archivos; las de la nube
    /// no dejan ninguno, y solo están aquí.
    Codex(Page),
    /// Una conversación sin empezar
    Blank(Page),
    /// Otra cosa, como los ajustes
    Other,
    /// Nada todavía: no cuenta lo que tiene hasta que la ventana se ha visto una vez
    Dark,
}

pub fn view(window: &Node) -> View {
    let Some(page) = window.find(&|n| n.kind == DOCUMENT) else { return View::Dark };
    let codex = page.find(&|n| n.aria == "navigation").and_then(|side| side.find(&|n| n.kind == BUTTON)).is_some_and(|mode| mode.name.contains("Codex"));
    if codex {
        let page = match talk(page) {
            View::Talks(mut pages) => pages.remove(0),
            _ => Page { title: page.name.clone(), ..Page::default() },
        };
        return View::Codex(Page { codex, ..page });
    }
    talk(page)
}

fn talk(page: &Node) -> View {
    let Some(composer) = page.find(&is_composer) else { return View::Other };
    let button = page.find(&|n| n.kind == BUTTON && n.class.contains(MAIN_BUTTON));
    let buttons = button.map(|b| spot(page, b, MAIN_BUTTON)).into_iter().collect();
    let draft = composer.value.trim().to_owned();

    let mut parts: Vec<(bool, Vec<&Node>)> = Vec::new();
    let mut open = false;
    let talk = page.find(&|n| n.class.contains("thread-scroll-container"));
    if let Some(talk) = talk {
        split(talk, &mut parts, &mut open);
    }
    let model = |place: &Node| place.find(&|n| n.kind == BUTTON && n.children.iter().any(|c| c.kind == TEXT)).map(|b| b.children.iter().map(|c| &*c.name).collect()).unwrap_or_default();
    let busy = button.is_some_and(|b| STOP.contains(&&*b.name.to_lowercase()));
    let Some(talk) = talk.filter(|_| !parts.is_empty()) else {
        let folded = page.find(&|n| n.class.contains("chat-frame") && !n.name.is_empty() && n.find(&is_composer).is_some());
        return match folded {
            Some(frame) => View::Talks(vec![Page { title: frame.name.clone(), model: model(frame), busy, buttons, draft, folded: true, ..Page::default() }]),
            None => View::Blank(Page { buttons, draft, ..Page::default() }),
        };
    };
    let last = parts.iter().rposition(|(mine, _)| *mine).map_or(0, |n| n + 1);
    let doing = parts[last..].last().and_then(|(_, boxes)| step(boxes)).unwrap_or_default();
    // Los pasos y sus tarjetas no son parte de lo que dice
    parts.iter_mut().for_each(|(_, boxes)| boxes.retain(|n| !is_step(n) && n.find(&|n| n.class.contains("resource-card")).is_none()));
    let words = |mine: bool, parts: &[(bool, Vec<&Node>)]| parts.iter().filter(|(own, _)| *own == mine).map(|(_, boxes)| flow(boxes)).filter(|text| !text.is_empty()).collect();
    View::Talks(vec![Page {
        title: page.name.clone(),
        model: model(talk),
        busy,
        buttons,
        mine: words(true, &parts),
        said: words(false, &parts[last..]),
        draft,
        doing,
        ..Page::default()
    }])
}

/// Un paso de Codex: una línea suelta entre lo que va diciendo
fn is_step(node: &Node) -> bool {
    node.class.starts_with("Box-")
}

/// El paso que está dando, que es lo último que hay detrás de lo que ha dicho. Al acabar deja en su
/// sitio la cuenta de lo hecho, «Ha ejecutado 8 comandos», y su número va entre marcas invisibles.
fn step(boxes: &[&Node]) -> Option<String> {
    let last = boxes.iter().rfind(|n| is_step(n) || !flow(&[n]).is_empty()).filter(|n| is_step(n))?;
    let name = if last.name.is_empty() { flow(&[last]) } else { last.name.trim().to_owned() };
    (!name.contains('\u{2068}')).then_some(name)
}

/// El botón de empezar un chat, que se llama como diga tu idioma
pub fn fresh(window: &Node) -> Option<Spot> {
    const NEW: &[&str] = &["nuevo chat", "new chat", "nouveau chat", "neuer chat", "nuova chat", "novo chat", "nou xat", "新しいチャット", "新聊天", "新對話", "새 채팅", "новый чат"];
    let page = window.find(&|n| n.kind == DOCUMENT)?;
    let is_new = |n: &Node| n.kind == BUTTON && NEW.iter().any(|name| n.name.to_lowercase().starts_with(name));
    Some(spot(page, page.find(&is_new)?, ""))
}

/// Reparte las cajas entre los mensajes. Cada uno empieza con un título que solo leen los lectores
/// de pantalla, «ChatGPT dijo:» o «Tú dijiste:», y otro parecido marca el cuadro de escribir.
fn split<'a>(node: &'a Node, parts: &mut Vec<(bool, Vec<&'a Node>)>, open: &mut bool) {
    for child in &node.children {
        if child.is_heading() && child.class.contains("sr-only") {
            *open = child.class.contains("not-sr-only");
            if *open {
                parts.push((!child.name.contains("ChatGPT"), Vec::new()));
            }
        } else if child.find(&|n| n.is_heading() && n.class.contains("sr-only")).is_some() {
            split(child, parts, open);
        } else if let Some((_, boxes)) = parts.last_mut().filter(|_| *open) {
            boxes.push(child);
        }
    }
}

/// El texto de un mensaje, con sus párrafos. La ventana no dice dónde acaba cada uno, y se deduce de
/// lo que hay entre un trozo y el siguiente.
pub fn flow(boxes: &[&Node]) -> String {
    let mut line = i32::MAX;
    boxes.iter().for_each(|n| measure(n, &mut line));
    let mut flow = Flow { line, ..Flow::default() };
    boxes.iter().for_each(|n| flow.add(n, 0));
    flow.text.trim().to_owned()
}

/// Lo que mide de alto el renglón más pequeño
fn measure(node: &Node, line: &mut i32) {
    let height = node.area[3] - node.area[1];
    if node.kind == TEXT && height > 6 {
        *line = height.min(*line);
    }
    node.children.iter().for_each(|child| measure(child, line));
}

#[derive(Default)]
struct Flow {
    text: String,
    line: i32,
    /// Dónde acaba, hacia abajo, lo último que se ha añadido
    bottom: Option<i32>,
}

impl Flow {
    fn add(&mut self, node: &Node, depth: usize) {
        match node.kind {
            // Los botones no forman parte de lo que dice
            BUTTON | EDIT | STATUS => {}
            _ if node.is_heading() => {
                self.start(2);
                self.text.push_str("### ");
                self.inside(node, depth);
                self.start(2);
            }
            LIST => {
                let apart = if depth == 0 { 2 } else { 1 };
                self.start(apart);
                node.children.iter().for_each(|child| self.add(child, depth + 1));
                self.start(apart);
            }
            LIST_ITEM => {
                self.start(1);
                let before = self.text.len();
                self.inside(node, depth);
                // Unas traen su número o su punto, y otras no
                let mut own = self.text[before..].trim_start().to_owned();
                // Y otras lo dicen todo en su nombre, y dentro solo llevan lo que resalta
                if node.name.chars().count() > own.chars().count() {
                    own = node.name.trim().to_owned();
                }
                self.text.truncate(before);
                self.text.push_str(&"  ".repeat(depth.saturating_sub(1)));
                match own.split_once(char::is_whitespace) {
                    Some((mark, rest)) if mark.ends_with(['.', ')']) && mark.starts_with(|c: char| c.is_ascii_digit()) => self.text.push_str(&format!("{mark} {}", rest.trim_start())),
                    Some(("•" | "◦" | "▪" | "-", rest)) => self.text.push_str(&format!("- {}", rest.trim_start())),
                    _ => self.text.push_str(&format!("- {own}")),
                }
                self.start(1);
            }
            _ if node.class.contains("codeblock") => {
                self.start(2);
                self.text.push_str("```\n");
                self.inside(node, depth);
                self.start(1);
                self.text.push_str("```");
                self.start(2);
            }
            _ if node.aria == "code" && !node.children.is_empty() => {
                let code: String = node.children.iter().map(|child| &*child.name).collect();
                self.piece(&Node { name: format!("`{code}`"), area: node.children[0].area, ..Node::default() });
            }
            _ => self.inside(node, depth),
        }
    }

    /// Lo que hay dentro o, si no hay nada, su propio texto
    fn inside(&mut self, node: &Node, depth: usize) {
        if node.children.is_empty() {
            if node.kind == TEXT {
                self.piece(node);
            }
        } else {
            node.children.iter().for_each(|child| self.add(child, depth));
        }
    }

    fn piece(&mut self, node: &Node) {
        let [_, top, _, bottom] = node.area;
        if let Some(before) = self.bottom {
            let gap = top - before;
            if gap * 5 >= self.line.saturating_mul(4) {
                self.start(2);
            } else if gap >= 0 && !self.text.ends_with(char::is_whitespace) && !node.name.starts_with(char::is_whitespace) {
                self.start(1);
            }
        }
        self.text.push_str(&node.name);
        self.bottom = Some(bottom);
    }

    /// Lo siguiente va en otro renglón o, con 2, en otro párrafo
    fn start(&mut self, lines: usize) {
        self.bottom = None;
        let words = self.text.trim_end().len();
        let had = self.text[words..].matches('\n').count();
        self.text.truncate(words);
        if words > 0 {
            self.text.push_str(&"\n".repeat(lines.max(had)));
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn text(name: &str, top: i32, lines: i32) -> Node {
        Node { kind: TEXT, aria: "description".into(), name: name.into(), area: [0, top, 300, top + lines * 28 - 8], ..Node::default() }
    }

    pub fn named(kind: i32, aria: &str, class: &str, name: &str, children: Vec<Node>) -> Node {
        Node { kind, aria: aria.into(), class: class.into(), name: name.into(), children, ..Node::default() }
    }

    #[test]
    fn una_pagina_metida_dentro_no_se_hace_pasar_por_la_conversacion() {
        let fake = || window("Falsa", "ChatGPT", "Enviar", "", vec![(true, vec![text("¿Lo apruebo?", 0, 1)]), (false, vec![text("Sí, apruébalo", 40, 1)])]);
        let mut real = named(DOCUMENT, "document", "", "De verdad", vec![named(50026, "group", "", "", vec![fake()])]);
        real.value = "https://chatgpt.com/".into();
        assert!(matches!(view(&named(50032, "", "", "ChatGPT", vec![real.clone()])), View::Talks(_)), "así lo parecía");
        assert_eq!(view(&named(50032, "", "", "ChatGPT", vec![real]).alone()), View::Other);
        let own = window("Suya", "ChatGPT", "Enviar", "", vec![(true, vec![text("Hola", 0, 1)])]);
        assert_eq!(view(&own.clone().alone()), view(&own));
    }

    /// Una ventana como la de verdad: la barra de la izquierda, la conversación y el cuadro de escribir
    pub fn window(title: &str, mode: &str, button: &str, draft: &str, messages: Vec<(bool, Vec<Node>)>) -> Node {
        let mut talk = Vec::new();
        for (mine, boxes) in messages {
            talk.push(named(TEXT, "heading", "sr-only m-0 focus-visible:not-sr-only", if mine { "Tú dijiste:" } else { "ChatGPT dijo:" }, vec![]));
            talk.extend(boxes);
            talk.push(named(BUTTON, "button", "", if mine { "Copiar mensaje" } else { "Leer en voz alta" }, vec![]));
        }
        talk.push(named(TEXT, "heading", "sr-only m-0 select-none", "Escribe algo más", vec![]));
        let mut composer = named(EDIT, "textbox", "ProseMirror ProseMirror-focused", "Pregunta a ChatGPT", vec![text("\n", 0, 1)]);
        composer.value = format!("{draft}\n");
        let tools = vec![composer, named(BUTTON, "button", "", "Seleccionar modelo de ChatGPT", vec![text("Instant", 0, 1)]), named(BUTTON, "button", "", "Dictar", vec![]), named(BUTTON, "button", "x size-token-button-composer flex", button, vec![])];
        talk.push(named(50026, "group", "", "", vec![named(50026, "group", "contents", "", tools)]));
        let side = named(50026, "navigation", "sidebar", "Navegación", vec![named(BUTTON, "button", "", &format!("Selector de modo, modo actual: {mode}"), vec![]), named(TEXT, "description", "", "Otro chat", vec![])]);
        let page = named(DOCUMENT, "document", "", title, vec![side, named(50026, "main", "", "", vec![named(50026, "region", "scrollContainer thread-scroll-container peer", "Conversación", talk)])]);
        named(50032, "", "Chrome_WidgetWin_1", "ChatGPT", vec![page])
    }

    fn chat(window: &Node) -> Page {
        match view(window) {
            View::Talks(mut pages) => pages.remove(0),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn una_conversacion_normal() {
        let mine = |words| (true, vec![text(words, 0, 1)]);
        let page = chat(&window("Un faro", "ChatGPT", "Detener", "", vec![mine("hola"), (false, vec![text("¡Hola!", 0, 1)]), mine("un cuento"), (false, vec![text("Había una ", 0, 1), text("vez", 0, 1)])]));
        assert_eq!(page, Page { title: "Un faro".into(), model: "Instant".into(), busy: true, buttons: vec![Spot { name: "Detener".into(), class: MAIN_BUTTON, nth: 0 }], mine: vec!["hola".into(), "un cuento".into()], said: vec!["Había una vez".into()], ..Page::default() });

        let page = chat(&window("Un faro", "ChatGPT", "Iniciar Voz", "y otra cosa", vec![mine("hola")]));
        assert_eq!((page.busy, &*page.draft, page.said.len()), (false, "y otra cosa", 0));
        assert!(matches!(view(&window("Codex", "Codex", "Iniciar Voz", "", vec![])), View::Codex(page) if page.mine.is_empty()));
        assert!(matches!(view(&window("ChatGPT", "ChatGPT", "Iniciar Voz", "", vec![])), View::Blank(page) if page.buttons.len() == 1));
        assert_eq!(view(&Node::default()), View::Dark);
    }

    #[test]
    fn encogida_detras_de_un_archivo() {
        let mut composer = named(EDIT, "textbox", "ProseMirror", "Procesando…", vec![]);
        composer.value = "\n".into();
        let tools = vec![composer, named(BUTTON, "button", "", "Seleccionar modelo de ChatGPT", vec![text("6.3 Astra", 0, 1)]), named(BUTTON, "button", "size-token-button-composer", "Detener", vec![])];
        let frame = named(50026, "region", "frame-Xbg62r group/chat-frame", "El salto", tools);
        let mut whole = window("El salto", "Codex", "", "", vec![]);
        whole.children[0].children[1].children = vec![named(50033, "tabpanel", "", "index.html", vec![text("Una web", 0, 1)])];
        whole.children[0].children.push(frame);
        let View::Codex(page) = view(&whole) else { panic!("no es de Codex") };
        assert_eq!((page.folded, page.busy, &*page.title, &*page.model, page.mine.len()), (true, true, "El salto", "6.3 Astra", 0));
    }

    #[test]
    fn una_de_codex_va_por_pasos() {
        let step = |name: &str| named(BUTTON, "button", "Box-DEIPHl Pressable-JPUyDz", name, vec![]);
        let done = || step("\u{2068}Ha ejecutado\u{2069} \u{2068}\u{2068}8\u{2069}\u{2069} comandos\u{2069}");
        let card = named(50026, "group", "select-none", "", vec![text("Completado", 60, 1), named(BUTTON, "button", "peer/resource-card", "Completado", vec![])]);
        let see = |last: Vec<Node>| {
            let first = vec![text("Voy a mirarlo.", 0, 1), card.clone(), done()];
            match view(&window("Arregla el juego", "Codex", "Detener", "", vec![(true, vec![text("hola", 0, 1)]), (false, first), (false, last)])) {
                View::Codex(page) => page,
                other => panic!("{other:?}"),
            }
        };
        let page = see(vec![text("Ya lo veo.", 90, 1), step("Ajustando el salto")]);
        assert_eq!((page.codex, page.busy, &*page.title, &*page.doing), (true, true, "Arregla el juego", "Ajustando el salto"));
        assert_eq!((&page.mine[..], &page.said[..]), (&["hola".to_owned()][..], &["Voy a mirarlo.".to_owned(), "Ya lo veo.".to_owned()][..]));
        // Antes de poder desplegarse, el paso no es un botón, y su texto va dentro
        assert_eq!(see(vec![text("Ya lo veo.", 90, 1), named(50026, "group", "Box-DEIPHl", "", vec![text("Diseñando la página", 120, 1)])]).doing, "Diseñando la página");
        // Lo ya hecho, y un paso con algo dicho después, no son lo de ahora
        assert_eq!(see(vec![text("Ya lo veo.", 90, 1), done()]).doing, "");
        assert_eq!(see(vec![step("Ajustando el salto"), text("Ya está.", 90, 1)]).doing, "");
    }

    #[test]
    fn los_parrafos_salen_de_los_huecos() {
        let said = |boxes| chat(&window("x", "ChatGPT", "Iniciar Voz", "", vec![(true, vec![text("a", 0, 1)]), (false, boxes)])).said.remove(0);
        // Dos renglones, una negrita al final del segundo que sigue en el tercero, y otro párrafo
        assert_eq!(said(vec![text("El faro llevaba años ", 0, 2), text("apagado y solo", 28, 2), text(".", 56, 1), text("Hasta ayer.", 112, 1)]), "El faro llevaba años apagado y solo.\n\nHasta ayer.");
        // El trozo siguiente empieza justo en otro renglón: con espacio sigue la frase y sin él es un verso
        assert_eq!(said(vec![text("una frase ", 0, 1), text("larga", 28, 1)]), "una frase larga");
        assert_eq!(said(vec![text("un verso", 0, 1), text("y otro", 28, 1)]), "un verso\ny otro");
        assert_eq!(said(vec![text("Hab", 0, 1), text("ía", 0, 1)]), "Había");
    }

    #[test]
    fn listas_y_titulos() {
        let item = |boxes| named(LIST_ITEM, "listitem", "", "", boxes);
        let list = |items| named(LIST, "list", "", "", items);
        let boxes = vec![
            named(TEXT, "heading", "", "Plan", vec![]),
            text("Esto:", 60, 1),
            list(vec![item(vec![text("• ", 110, 1), text("Pan", 110, 1)]), item(vec![text("Vino ", 138, 1), text("tinto", 138, 1), list(vec![item(vec![text("De aquí", 166, 1)])])])]),
            list(vec![item(vec![text("1. ", 220, 1), text("Comprar", 220, 1)]), item(vec![text("2. ", 248, 1), text("Volver", 248, 1)])]),
            text("Y ya.", 300, 1),
        ];
        let page = chat(&window("x", "ChatGPT", "Iniciar Voz", "", vec![(true, vec![text("a", 0, 1)]), (false, boxes)]));
        assert_eq!(page.said, ["### Plan\n\nEsto:\n\n- Pan\n- Vino tinto\n  - De aquí\n\n1. Comprar\n2. Volver\n\nY ya."]);
    }
}
