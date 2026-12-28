//! La forma de una ventana que Steerbar no entiende, para poder arreglarlo si la aplicación la cambia:
//! qué cajas y botones tiene y cuánto mide cada texto. Lo que dicen no se guarda: de un texto se
//! apunta su largo, y de un botón, las palabras que están en [`WORDS`].

use std::cmp::Reverse;
use std::fmt::Write as _;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::page::{DOCUMENT, Node, TEXT};
use crate::link::dir;

/// Las únicas palabras que se apuntan tal cual: las de los botones de cualquier chat
const WORDS: &[&str] = &[
    "a", "abrir", "actions", "acciones", "adjuntar", "again", "allow", "always", "answer", "aprobar", "approve", "archivos", "attach", "audio", "barra", "buena", "buscar", "cancel", "cancelar", "cerrar", "chat", "chatgpt", "close", "cloud", "codex", "collapse",
    "composer", "compartir", "contraer", "conversación", "copiar", "copy", "de", "del", "deny", "denegar", "detener", "dicho", "dictado", "dictar", "dictate", "dijiste", "dijo", "edit", "editar", "el", "elegir", "en", "enviar", "escribe", "escuchar", "expandir",
    "files", "generación", "generando", "good", "haz", "instant", "interrumpir", "la", "lateral", "leer", "light", "local", "mala", "más", "maximize", "maximizar", "mensaje", "menu", "menú", "message", "minimize", "minimizar", "mode", "model", "modelo", "modo",
    "more", "mostrar", "new", "nube", "nueva", "nuevo", "ocultar", "open", "opciones", "options", "parar", "pensando", "pensamiento", "permitir", "pregunta", "prompt", "pregúntale", "read", "reasoning", "razonamiento", "reintentar", "rechazar", "regenerar",
    "regenerate", "respondiendo", "responder", "response", "restaurar", "respuesta", "retry", "said", "search", "selector", "send", "share", "sidebar", "siempre", "skip", "omitir", "start", "stop", "streaming", "thinking", "thought", "to", "transcripción",
    "of", "steps", "tasks", "complete", "completed", "current", "is", "now", "thinking", "session", "local", "environment", "entorno", "folder", "carpeta", "select", "seleccionar", "worktree", "branch", "rama", "plan", "auto", "edits",
    "claude", "reply", "responde", "respondió", "responded", "contenido", "artifact", "artefacto", "proyecto", "proyectos", "projects", "project", "chats", "recents", "recientes", "cowork", "code", "tareas", "tasks", "task", "tarea", "scheduled", "programadas", "write", "escribir", "usage", "uso", "limit", "límite", "extended", "ampliado",
    "research", "investigación", "incognito", "incógnito", "opus", "sonnet", "haiku", "fable", "effort", "esfuerzo", "max", "máx", "weekly", "semanal", "semana", "5-hour", "hour", "hora", "horas", "all", "todos", "models", "modelos", "resets", "reinicia", "context", "contexto", "compacts", "automatically", "used", "usado", "approaching", "scroll", "desplazarse", "progress", "progreso", "working", "trabajando", "permission", "permiso", "permisos", "thread", "hilo", "threads", "hilos", "customize", "personalizar", "home", "inicio", "back", "atrás", "forward", "adelante",
    "main", "principal", "skip", "content", "running", "ejecutando", "using", "usando", "done", "hecho", "steps", "pasos", "step", "paso", "show", "hide", "give", "positive", "negative", "feedback", "comentarios", "positivos", "negativos", "plus", "alternar", "toggle", "pinned", "fijados", "starred", "favoritos", "add", "añadir", "agregar", "session", "sesión", "sessions", "sesiones",
    "try", "tu", "usar", "use", "ventana", "version", "versión", "voice", "voz", "window", "work", "y", "you", "your", "ajustes", "settings", "ahora", "now", "saltar", "jump", "bottom", "final", "abajo", "ir", "al", "bad", "like", "alta", "aloud", "botón",
];

/// La guarda en `ventana-<aplicación>-<sitio>.txt`, como mucho una cada cinco segundos
/// y arriba, qué ha entendido Steerbar de ella
pub fn keep(window: &Node, app: &str, about: &str) {
    static LAST: Mutex<Option<(u64, Instant)>> = Mutex::new(None);
    let (now, mut last) = (shape(window), LAST.lock().unwrap_or_else(|e| e.into_inner()));
    if last.is_some_and(|(shape, at)| shape == now || at.elapsed() < Duration::from_secs(5)) {
        return;
    }
    *last = Some((now, Instant::now()));
    let mut text = format!("{} cajas, {about}\n", window.count());
    draw(window, 0, &mut text);
    let _ = fs::write(dir().join(format!("ventana-{app}{}.txt", place(window))), text);
}

/// En qué parte de la aplicación está, por los dos primeros tramos de su dirección: «-code-new»
fn place(window: &Node) -> String {
    let page = window.find(&|n| n.kind == DOCUMENT && n.value.contains("://")).map(|n| &*n.value).unwrap_or_default();
    let path = page.splitn(4, '/').nth(3).unwrap_or_default().split(['?', '#']).next().unwrap_or_default();
    path.split('/').take(2).filter(|part| !part.is_empty() && PARTS.contains(part) && !part.contains('.')).map(|part| format!("-{part}")).collect()
}

fn shape(node: &Node) -> u64 {
    let mut hasher = DefaultHasher::new();
    (node.kind, &node.id, &node.class, &node.aria, node.children.iter().map(shape).collect::<Vec<_>>()).hash(&mut hasher);
    hasher.finish()
}

fn draw(node: &Node, depth: usize, text: &mut String) {
    if text.len() > 400_000 {
        return;
    }
    let short = |s: &str, max| s.chars().take(max).collect::<String>().replace(['\n', '\r'], " ");
    let _ = write!(text, "{}{}", " ".repeat(depth), kind_name(node.kind));
    for (sign, s, max) in [("#", &node.id, 60), ("~", &node.aria, 30), (".", &node.class, 70)] {
        if !s.is_empty() {
            let _ = write!(text, " {sign}{}", short(s, max));
        }
    }
    if !node.name.is_empty() {
        let button = node.kind != TEXT && node.kind != DOCUMENT || node.aria == "heading";
        // Un tiempo o un porcentaje, como «12m 43s», no cuenta nada de nadie
        let clock = node.name.len() < 14 && node.name.chars().all(|c| c.is_ascii_digit() || " hms.:·()%,".contains(c));
        let _ = write!(text, " «{}»", if clock { digits(&node.name) } else if button { known(&node.name) } else { node.name.chars().count().to_string() });
    }
    if !node.value.is_empty() {
        let _ = write!(text, " ={}", address(&node.value));
    }
    text.push('\n');
    // De una lista larga bastan el principio, el final y lo más grande de en medio
    let count = node.children.len();
    let mut shown: Vec<_> = (0..count).collect();
    if count > 14 {
        shown.sort_by_key(|&n| if (6..count - 6).contains(&n) { Reverse(node.children[n].count()) } else { Reverse(usize::MAX) });
        shown.truncate(16);
        shown.sort_unstable();
    }
    let mut next = 0;
    for n in shown {
        if n > next {
            let _ = writeln!(text, "{}… {} más", " ".repeat(depth + 1), n - next);
        }
        draw(&node.children[n], depth + 1, text);
        next = n + 1;
    }
}

/// De un número, cuántas cifras tiene
fn digits(text: &str) -> String {
    text.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect()
}

/// De un nombre, las palabras conocidas; del resto, solo cuánto miden
fn known(name: &str) -> String {
    let count = name.chars().count();
    if count > 60 {
        // De uno largo, cómo empieza
        let start: Vec<_> = name.split_whitespace().take(7).collect();
        return format!("{} … {count}", known(&start.join(" ").chars().take(60).collect::<String>()));
    }
    let words = name.split_whitespace().map(|word| {
        let plain = word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        // Un signo suelto no dice nada, y si se tapa parece otro
        if plain.is_empty() || WORDS.contains(&&*plain) { word.to_owned() } else if plain.parse::<u8>().is_ok() { digits(word) } else { "·".repeat(word.chars().count()) }
    });
    words.collect::<Vec<_>>().join(" ")
}

/// Los sitios que se siguen y sus partes. De los demás no hay que apuntar por dónde andas.
const SITES: &[&str] = &["claude.ai", "chatgpt.com"];
const PARTS: &[&str] = &["", "-", "c", "chat", "chats", "code", "codex", "g", "index.html", "library", "local", "new", "project", "projects", "recents", "settings", "task", "tasks"];

/// De una dirección, la forma: el sitio y el primer tramo del camino
fn address(value: &str) -> String {
    match value.split_once("://") {
        Some((scheme, rest)) if scheme.len() < 12 => {
            let path: Vec<_> = rest.split(['?', '#']).next().unwrap_or_default().split('/').collect();
            let shown = path.iter().enumerate().map(|(n, part)| if if n == 0 { SITES.contains(part) || part.len() < 2 } else { n == 1 && PARTS.contains(part) } { (*part).to_owned() } else { "·".repeat(part.chars().count().min(40)) });
            format!("{scheme}://{}", shown.collect::<Vec<_>>().join("/"))
        }
        _ => value.chars().count().to_string(),
    }
}

fn kind_name(kind: i32) -> String {
    const NAMES: [&str; 41] = [
        "Button", "Calendar", "CheckBox", "ComboBox", "Edit", "Hyperlink", "Image", "ListItem", "List", "Menu", "MenuBar", "MenuItem", "ProgressBar", "RadioButton", "ScrollBar", "Slider", "Spinner", "StatusBar", "Tab", "TabItem", "Text", "ToolBar", "ToolTip", "Tree", "TreeItem",
        "Custom", "Group", "Thumb", "DataGrid", "DataItem", "Document", "SplitButton", "Window", "Pane", "Header", "HeaderItem", "Table", "TitleBar", "Separator", "SemanticZoom", "AppBar",
    ];
    usize::try_from(kind - 50000).ok().and_then(|n| NAMES.get(n)).map_or_else(|| kind.to_string(), |name| (*name).to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn de_una_lista_larga_no_se_deja_lo_grande() {
        let text = |n: usize| Node { kind: TEXT, name: "x".repeat(n), ..Node::default() };
        let mut children: Vec<_> = (1..=30).map(text).collect();
        children[14].children = vec![text(99)];
        let mut out = String::new();
        draw(&Node { children, ..Node::default() }, 0, &mut out);
        assert!(out.contains("«1»") && out.contains("«30»") && out.contains("«99»") && out.contains("más"), "{out}");
        assert_eq!(out.lines().filter(|l| l.contains("Text")).count(), 17);
    }

    #[test]
    fn no_apunta_lo_que_dicen() {
        assert_eq!(known("Detener streaming"), "Detener streaming");
        assert_eq!(known("Más opciones de Regalo para Ana"), "Más opciones de ······ ···· ···");
        assert_eq!(known("Regalo — Claude"), "······ — Claude");
        assert_eq!(address("https://chatgpt.com/c/6a4b-22"), "https://chatgpt.com/c/·······");
        assert_eq!(address("https://intranet.miempresa.es/ana/nominas"), "https://·····················/···/·······");
        assert_eq!(address("hola qué tal"), "12");
        assert_eq!((digits("12m 43s"), known("PIN 45")), ("00m 00s".into(), "··· 00".into()));
        let at = |address: &str| place(&Node { kind: DOCUMENT, value: address.into(), ..Node::default() });
        assert_eq!((at("https://claude.ai/code/new?q=hola"), at("https://claude.ai/chat/6a4b-22"), at("app://-/index.html")), ("-code-new".into(), "-chat".into(), String::new()));
    }
}
