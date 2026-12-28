'use strict'
/* Steerbar · cómo se cuenta lo que hace un agente */

const clip = (t, n) => (t.length > n ? t.slice(0, n - 1).trimEnd() + '…' : t)
const file = path => (path ?? '').split(/[\\/]/).at(-1)
const host = url => { try { return new URL(url).host } catch { return url ?? '' } }

/* Herramientas de la app de escritorio y del navegador */
const NAMES = {
  screenshot: 'Mirar la pantalla', app_screenshot: 'Mirar una ventana', zoom: 'Mirar de cerca', app_zoom: 'Mirar de cerca',
  left_click: 'Hacer clic', right_click: 'Hacer clic derecho', middle_click: 'Hacer clic', double_click: 'Hacer doble clic', triple_click: 'Hacer triple clic', app_click: 'Hacer clic',
  left_click_drag: 'Arrastrar', mouse_move: 'Mover el ratón', scroll: 'Desplazarse', app_scroll: 'Desplazarse', type: 'Escribir con el teclado', app_type: 'Escribir con el teclado', key: 'Pulsar una tecla', app_key: 'Pulsar una tecla',
  computer_batch: 'Varios pasos en la pantalla', app_batch: 'Varios pasos en una ventana', app_menu: 'Usar un menú', app_list_windows: 'Buscar ventanas', app_ax_find: 'Buscar un botón', wait: 'Esperar un momento', wait_agent: 'Esperar a sus subagentes', view_image: 'Mirar una imagen', generate_image: 'Crear una imagen',
  navigate: 'Abrir una página', computer: 'Usar el navegador', read_page: 'Leer la página', get_page_text: 'Leer la página', find: 'Buscar en la página', form_input: 'Rellenar un campo',
  request_access: 'Pedirte usar una aplicación', request_full_control: 'Pedirte el control de la pantalla', request_directory: 'Pedirte una carpeta', set_setting: 'Pedirte cambiar un ajuste',
}

/* Las que abren una ventana de Claude para pedirte algo. Steerbar no puede contestarlas. */
const DIALOGS = {
  request_access: i => 'Quiere usar ' + (i.apps || 'una aplicación') + '.',
  request_full_control: () => 'Quiere controlar toda la pantalla.',
  request_directory: () => 'Quiere entrar en otra carpeta.',
  set_setting: () => 'Quiere cambiar un ajuste.',
}
const mcp = tool => /^mcp__(.+?)__(.+)$/.exec(tool)
const dialogOf = t => { const m = mcp(t.name); return m && /^(computer-use|ccd_)/.test(m[1]) ? DIALOGS[m[2]]?.(t.input) : undefined }

/* Llevan la cuenta del trabajo, pero no son trabajo */
const HIDDEN = /^Task(Create|Update|List|Get|Stop|Output)$|^TodoWrite$|^ToolSearch$|^mcp__ccd_(turn__|session__mark_chapter)/

/* Qué hace una herramienta, en pocas palabras */
function brief(tool, i = {}) {
  switch (tool) {
    case 'Bash': case 'PowerShell': return i.description || i.command || tool
    case 'Paso': return i.description       // lo dice la ventana de la aplicación, ya contado
    case 'Read': return 'Leer ' + file(i.file_path)
    case 'Write': return 'Escribir ' + file(i.file_path)
    case 'Edit': return 'Cambiar ' + file(i.file_path)
    case 'NotebookEdit': return 'Cambiar ' + file(i.notebook_path)
    case 'Grep': case 'Glob': return 'Buscar ' + (i.pattern ?? '')
    case 'WebFetch': return 'Abrir ' + host(i.url)
    case 'WebSearch': return 'Buscar en internet: ' + (i.query ?? '')
    case 'Agent': case 'Task': return 'Subagente: ' + (i.description ?? '')
    case 'Skill': return 'Usar ' + (i.skill || i.name || 'una skill')
    case 'AskUserQuestion': return 'Preguntarte'
    case 'ExitPlanMode': return 'Proponerte un plan'
  }
  const m = mcp(tool)
  if (!m) return tool
  return (i.url && 'Abrir ' + host(i.url)) || NAMES[m[2]] || m[2].replaceAll('_', ' ') + ' (' + m[1].replaceAll('_', ' ') + ')'
}

/* Lo mismo mientras lo hace: «Leer mapa.png» → «Leyendo mapa.png» */
const DOING = {
  Leer: 'Leyendo', Escribir: 'Escribiendo', Cambiar: 'Cambiando', Buscar: 'Buscando', Abrir: 'Abriendo', Usar: 'Usando', Mirar: 'Mirando', Hacer: 'Haciendo',
  Arrastrar: 'Arrastrando', Mover: 'Moviendo', Desplazarse: 'Desplazándose', Pulsar: 'Pulsando', Rellenar: 'Rellenando', Esperar: 'Esperando', Crear: 'Creando',
  Pedirte: 'Pidiéndote', Preguntarte: 'Preguntándote', Proponerte: 'Proponiéndote',
}
function doing(tool, i) {
  if (tool === 'Bash' || tool === 'PowerShell') return i.description || 'Ejecutando ' + (i.command ?? '')
  if (tool === 'Paso') return i.description
  return brief(tool, i).replace(/^\S+/, w => DOING[w] ?? w)
}

/* Qué pide. Cabe en una línea, y debajo va el comando o el archivo entero */
const ASKS = {
  Bash: 'Quiere ejecutar un comando', PowerShell: 'Quiere ejecutar un comando',
  Write: 'Quiere escribir un archivo', Edit: 'Quiere cambiar un archivo', NotebookEdit: 'Quiere cambiar un cuaderno',
  apply_patch: 'Quiere cambiar archivos', Read: 'Quiere leer un archivo', WebFetch: 'Quiere abrir una página web', WebSearch: 'Quiere buscar en internet',
}

function clock(ms) {
  const t = Math.max(0, Math.floor(ms / 1000)), h = Math.floor(t / 3600), m = Math.floor(t / 60) % 60, two = x => String(x).padStart(2, '0')
  return h ? `${h}h ${two(m)}m ${two(t % 60)}s` : m ? `${m}m ${two(t % 60)}s` : t + 's'
}
