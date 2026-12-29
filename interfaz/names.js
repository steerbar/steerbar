'use strict'
/* Steerbar · cómo se cuenta lo que hace un agente */

const clip = (t, n) => (t.length > n ? t.slice(0, n - 1).trimEnd() + '…' : t)
const file = path => (path ?? '').split(/[\\/]/).at(-1)
const host = url => { try { return new URL(url).host } catch { return url ?? '' } }

/* Herramientas de la app de escritorio y del navegador */
const NAMES = {
  screenshot: 'screen', app_screenshot: 'window', zoom: 'zoom', app_zoom: 'zoom',
  left_click: 'click', right_click: 'right', middle_click: 'click', double_click: 'double', triple_click: 'triple', app_click: 'click',
  left_click_drag: 'drag', mouse_move: 'move', scroll: 'scroll', app_scroll: 'scroll', type: 'type', app_type: 'type', key: 'key', app_key: 'key',
  computer_batch: 'batch', app_batch: 'appBatch', app_menu: 'menu', app_list_windows: 'windows', app_ax_find: 'button', wait: 'wait', wait_agent: 'agents', view_image: 'image', generate_image: 'generate',
  navigate: 'page', computer: 'browser', read_page: 'readPage', get_page_text: 'readPage', find: 'find', form_input: 'field',
  request_access: 'access', request_full_control: 'control', request_directory: 'folder', set_setting: 'setting',
}

/* Las que abren una ventana de Claude para pedirte algo. Steerbar no puede contestarlas. */
const DIALOGS = {
  request_access: i => i.apps ? tr('dialog.app', { apps: i.apps }) : tr('dialog.access'),
  request_full_control: () => tr('dialog.control'),
  request_directory: () => tr('dialog.folder'),
  set_setting: () => tr('dialog.setting'),
}
const mcp = tool => /^mcp__(.+?)__(.+)$/.exec(tool)
const dialogOf = t => { const m = mcp(t.name); return m && /^(computer-use|ccd_)/.test(m[1]) ? DIALOGS[m[2]]?.(t.input) : undefined }

/* Llevan la cuenta del trabajo, pero no son trabajo */
const HIDDEN = /^Task(Create|Update|List|Get|Stop|Output)$|^TodoWrite$|^ToolSearch$|^mcp__ccd_(turn__|session__mark_chapter)/

/* Codex cambia varios archivos de una vez: se dice el primero y cuántos más */
const edited = i => !i.file_path ? tr('tool.files') : i.more ? tr('tool.more', { file: file(i.file_path), count: i.more }) : file(i.file_path)

/* Cada idioma da la acción y su estado en curso por separado. Los nombres de herramientas,
   las órdenes y las descripciones del agente nunca se conjugan. */
function brief(tool, i = {}, active = false) {
  const action = (id, value) => tr((active ? 'doing.' : 'tool.') + id, { value })
  switch (tool) {
    case 'Bash': case 'PowerShell': return i.description || (active ? tr('doing.command', { command: i.command }) : i.command || tool)
    case 'Paso': return i.description
    case 'Read': return action('read', file(i.file_path))
    case 'Write': return action('write', edited(i))
    case 'Edit': return action('edit', edited(i))
    case 'NotebookEdit': return action('edit', file(i.notebook_path))
    case 'Grep': case 'Glob': return action('search', i.pattern)
    case 'WebFetch': return action('open', host(i.url))
    case 'WebSearch': return action('web', i.query)
    case 'Agent': case 'Task': return action('agent', i.description)
    case 'Skill': return action('skill', i.skill || i.name || tr('tool.someSkill'))
    case 'AskUserQuestion': return action('question')
    case 'ExitPlanMode': return action('plan')
  }
  const m = mcp(tool)
  if (!m) return tool
  if (i.url) return action('open', host(i.url))
  if (Object.hasOwn(NAMES, m[2])) return action(NAMES[m[2]])
  return m[2].replaceAll('_', ' ') + ' (' + m[1].replaceAll('_', ' ') + ')'
}
const doing = (tool, i) => brief(tool, i, true)

/* El dibujo de la cara mientras la usa (gestos.js). Leer no lleva: ya lo hace ella con los ojos. */
const ART = {
  Read: '', Grep: 'search', Glob: 'search', WebSearch: 'search', WebFetch: 'web',
  Write: 'edit', Edit: 'edit', NotebookEdit: 'edit', Bash: 'command', PowerShell: 'command', Agent: 'team', Task: 'team',
  view_image: '', find: 'search', app_ax_find: 'search', wait_agent: 'team', generate_image: 'other',
}
function artOf({ name, input }) {
  if (Object.hasOwn(ART, name)) return ART[name]
  const m = mcp(name)
  if (!m || Object.hasOwn(DIALOGS, m[2])) return 'other'
  if (input?.url) return 'web'
  // Las demás con nombre propio son del ratón, el teclado o el navegador
  return Object.hasOwn(ART, m[2]) ? ART[m[2]] : Object.hasOwn(NAMES, m[2]) ? 'click' : 'other'
}

/* Qué pide. Cabe en una línea, y debajo va el comando o el archivo entero */
const ASKS = {
  Bash: 'ask.command', PowerShell: 'ask.command',
  Write: 'ask.write', Edit: 'ask.edit', NotebookEdit: 'ask.notebook',
  apply_patch: 'ask.patch', Read: 'ask.read', WebFetch: 'ask.open', WebSearch: 'ask.search',
}

function clock(ms) {
  const t = Math.max(0, Math.floor(ms / 1000)), h = Math.floor(t / 3600), m = Math.floor(t / 60) % 60, two = x => String(x).padStart(2, '0')
  const s = t % 60
  return h ? tr('time.hms', { h, m: two(m), s: two(s) }) : m ? tr('time.ms', { m, s: two(s) }) : tr('time.s', { s })
}
