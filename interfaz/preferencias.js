'use strict'
/* Steerbar · lo que elige la persona
   Se guarda en este ordenador. Los títulos originales de los agentes se conservan. */
const views = () => [tr('session.all'),tr('session.pins'),tr('session.active'),tr('session.manual')]
const defaultView = () => ({ mode: 0, project: '', favorites: [], selected: [] })
/* `views` va por el nombre del agente, para que cada uno conserve la suya aunque cambie de puesto */
/* `welcomed` es falso mientras no se terminen los primeros pasos */
const preferences = { aliases: new Map(), views: {}, width: 330, idle: 5, welcomed: true, language: 'auto' }
let devices = null, settingsLoaded = false, writingSettings = Promise.resolve(), settingError = ''
const sessionRef = s => JSON.stringify([APPS[appOf(s)].id, s.id])
const viewOf = a => preferences.views[APPS[a].id] ??= defaultView()
/* De las conversaciones de ChatGPT no se elige por proyecto: las de su ventana no lo dicen */
const hasProjects = id => id !== 'chatgpt'
const originalName = s => s.name || s.title || s.project || APPS[appOf(s)].name
const favorite = s => viewOf(appOf(s)).favorites.includes(sessionRef(s))
const projectName = s => s.project && !scratch(s) ? s.project : ''

function passesFilter(s) {
  const view = viewOf(appOf(s))
  if (awaits(s)) return true
  if (s.auto) return false
  if (view.project && projectName(s) !== view.project) return false
  if (view.mode === 1) return favorite(s)
  if (view.mode === 2) return favorite(s) || s.status === 'busy'
  if (view.mode === 3) return view.selected.includes(sessionRef(s))
  return true
}

function saveView() {
  if (shell && settingsLoaded) {
    const value = { ...preferences, aliases: Array.from(preferences.aliases) }
    writingSettings = writingSettings.then(async () => {
      const r = await api('/ui/shell', { action: 'preferences', value })
      settingError = r.ok ? '' : r.reason
      refresh()
    })
  }
  refresh()
}

async function restoreView() {
  if (!shell || settingsLoaded) return
  const r = await api('/ui/shell', { action: 'preferences' })
  if (!r.ok) { settingError = r.reason; applyLanguage('auto'); refresh(); return }
  const v = r.value
  systemLanguage = r.systemLanguage ?? browserLanguage()
  preferences.language = validLanguage(v?.language)
  applyLanguage(preferences.language)
  if (v && typeof v === 'object') {
    if (Array.isArray(v.aliases)) preferences.aliases = new Map(v.aliases.filter(x => Array.isArray(x) && x.length === 2 && x.every(y => typeof y === 'string')))
    // Hasta la 0.9 eran dos en una lista: la de Claude y la de ChatGPT
    const saved = Array.isArray(v.views) ? { claude: v.views[0], chatgpt: v.views[1] } : v.views
    for (const [id, stored] of Object.entries(saved ?? {})) {
      if (!stored || typeof stored !== 'object') continue
      const view = preferences.views[id] = defaultView()
      if (Number.isInteger(stored.mode) && views()[stored.mode]) view.mode = stored.mode
      if (hasProjects(id) && typeof stored.project === 'string') view.project = stored.project
      for (const key of ['favorites','selected']) if (Array.isArray(stored[key])) view[key] = stored[key].filter(x => typeof x === 'string')
    }
    if ([0,1,5,10,15].includes(v.idle)) preferences.idle = v.idle
    if (Number.isFinite(v.width)) resizeCard(v.width)
  }
  // Quien ya la usaba antes de que los hubiera no los necesita
  preferences.welcomed = !!v && v.welcomed !== false
  settingsLoaded = true
  if (!preferences.welcomed) startSetup()
  refresh()
}

async function detectApps() {
  if (!shell) return
  const r = await api('/ui/shell', { action: 'providers' })
  if (r.ok && typeof r.claude === 'boolean' && typeof r.chatgpt === 'boolean') {
    devices = { claude: r.claude, chatgpt: r.chatgpt }
    refresh()
  }
}

function toggleIn(list, id) {
  const i = list.indexOf(id)
  if (i < 0) list.push(id)
  else list.splice(i, 1)
}

function chooseView(mode, project = '') {
  const view = viewOf(app)
  view.mode = mode
  view.project = project
  const candidates = ofApp(app).filter(s => s.online && passesFilter(s))
  const next = candidates.find(s => s === shown(app)) || candidates.find(s => s.status === 'busy') || candidates[0]
  if (!topNotice(app)) go(app, next ? keyOf(next) : '')
  else openPanel('')
  saveView()
}

let editingSession = ''
function editSession(s) {
  if (!s) return
  editingSession = s.id
  if (panel === 'personal') panel = ''
  openPanel('personal')
}

function localPanel() {
  const s = sessions.get(editingSession)
  if (!s) return [el('p', 'muted', tr('session.closed'))]
  const view = viewOf(appOf(s)), id = sessionRef(s)
  const field = el('input', 'alias')
  field.type = 'text'
  field.autocomplete = 'off'
  field.ariaLabel = tr('session.alias')
  field.maxLength = 100
  field.value = preferences.aliases.get(id) || ''
  field.placeholder = originalName(s)
  field.onpointerdown = () => window_('focus')
  field.onblur = releaseTypingFocus
  const apply = () => {
    const next = field.value.trim()
    if (next && next !== originalName(s)) preferences.aliases.set(id, next)
    else preferences.aliases.delete(id)
    field.blur()
    saveView()
    openPanel('')
  }
  field.onkeydown = e => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); apply() } }
  const tools = el('div', 'session-tools')
  tools.append(button(tr('session.save'), 'link', apply), button(tr('session.reset'), 'link', () => { field.value = ''; apply() }))
  const toggle = (list, yes, no) => {
    const b = button(list.includes(id) ? yes : no, 'pref-row', () => {
      toggleIn(list, id)
      b.textContent = list.includes(id) ? yes : no
      b.ariaPressed = String(list.includes(id))
      saveView()
    })
    b.ariaPressed = String(list.includes(id))
    return b
  }
  return [el('div', 'muted', tr('session.local', { name: originalName(s) })), field, tools,
    toggle(view.favorites, tr('session.unpin'), tr('session.pin')),
    toggle(view.selected, tr('session.remove'), tr('session.include'))]
}

function filtersPanel() {
  const view = viewOf(app), { id, name } = APPS[app]
  const projects = hasProjects(id) ? [...new Set(ofApp(app).filter(s => s.online).map(projectName).filter(Boolean))].sort((a,b) => a.localeCompare(b, locale)) : []
  return [
    ...views().map((label, mode) => item(label, '', view.mode === mode && !view.project, () => chooseView(mode))),
    el('div', 'muted', tr('session.hint')),
    ...(projects.length ? [el('h3', '', tr('session.projects', { name })), ...projects.map(project => item(project, tr('session.threads'), view.project === project, () => chooseView(0, project)))] : [])
  ]
}

function viewTools() {
  const tools = el('div', 'session-tools')
  const s = shown(app), view = viewOf(app)
  tools.append(button(view.project || views()[view.mode], 'link', () => openPanel('filters')))
  if (s) tools.append(button(tr('session.title'), 'link', () => editSession(s)))
  return [tools]
}

let desktopOptions = {}, lastActivity = Date.now(), resting = false
let choosing = false

async function syncOptions(change = {}) {
  if (!shell || choosing) return
  choosing = true
  const r = await api('/ui/shell', { action: 'options', ...change })
  choosing = false
  if (r.ok) desktopOptions = r
  else settingError = r.reason
  refresh()
}

function optionToggles() {
  if (!shell) return []
  const toggle = (name, label) => {
    const b = button(label, 'pref-row', () => syncOptions({ [name]: !desktopOptions[name] }))
    b.ariaPressed = String(!!desktopOptions[name])
    b.disabled = typeof desktopOptions[name] !== 'boolean'
    return b
  }
  return [
    toggle('captured', tr('options.capture')),
    toggle('gesture', tr('options.move')),
    toggle('updates', desktopOptions.version ? tr('options.current', { version: desktopOptions.version }) : tr('options.updates')),
  ]
}

function sizeChoices() {
  const size = el('div', 'session-tools')
  for (const [label, width] of [[tr('options.small'),294], [tr('options.normal'),330], [tr('options.wide'),400]]) {
    const b = button(label, 'link', () => { resizeCard(width, true); saveView() })
    b.ariaPressed = String(preferences.width === width)
    size.append(b)
  }
  return size
}

/* Tras cuántos minutos sin nada en marcha sale «Ready to Create» */
function restChoices() {
  const clock = el('div', 'session-tools')
  for (const minutes of [0,1,5,10,15]) {
    const b = button(minutes ? tr('time.minutes', { minutes }) : tr('options.never'), 'link', () => {
      preferences.idle = minutes
      lastActivity = Date.now()
      saveView()
    })
    b.ariaPressed = String(preferences.idle === minutes)
    clock.append(b)
  }
  return clock
}

function languageChoices() {
  const box = el('div', 'session-tools languages')
  box.setAttribute('role', 'group')
  box.ariaLabel = tr('language.title')
  const labels = [['auto', tr('language.auto')], ...Object.entries(catalogs).map(([id, c]) => [id, c.name])]
  for (const [id, label] of labels) {
    const b = button(label, 'link', () => {
      if (preferences.language === id && locale === (id === 'auto' ? systemLanguage : id)) return
      preferences.language = id
      applyLanguage(id)
      saveView()
    })
    b.ariaPressed = String(id === preferences.language)
    b.dataset.language = id
    if (id !== 'auto') b.lang = id
    box.append(b)
  }
  return [el('h3', '', tr('language.title')), box]
}

function optionsPanel() {
  return [
    ...languageChoices(),
    ...optionToggles(),
    el('h3', '', tr('options.width', { width: preferences.width })), sizeChoices(),
    el('div', 'muted', fixedPosition ? tr('options.fixed') : tr('options.resize')),
    el('h3', '', tr('options.idle')), restChoices(),
    el('div', 'muted', tr('options.shortcut')),
    item(tr('options.theme'), skinName(), false, () => openPanel('skins')),
    item(tr('options.setup'), tr('options.guide'), false, startSetup),
    ...(settingError ? [el('p', 'error', settingError)] : [])
  ]
}

function resizeCard(n, notify = true) {
  const width = Math.round(clamp(n, 294, 400))
  preferences.width = width
  stage.style.setProperty('--card', width + 'px')
  stage.classList.toggle('compact', width < 318)
  stage.classList.toggle('wide-card', width >= 364)
  if (notify && shell) locate('where', { width })
  refresh()
  shape()
}

function markActivity() {
  lastActivity = Date.now()
  if (resting) { resting = false; refresh() }
}

function updateRest(now = Date.now()) {
  const busy = !preferences.idle || awaitingSnapshot || offline || talk.on || talk.ending || input.value || drafts.size ||
    panel || sent.size || here() === NEW || !connected().length || document.activeElement === input ||
    (opened && !resting) || [...sessions.values()].some(s => s.online && attended(s) && (s.status === 'busy' || s.status === 'waiting')) ||
    state.some(st => st.draft || st.notices.some(n => needsReply(n) || n.queue || n.bad && !n.far))
  if (busy) lastActivity = now
  const next = !busy && now - lastActivity >= preferences.idle * 60000
  if (next !== resting) {
    resting = next
    if (resting) opened = false
    refresh()
  }
}

function quickCreate() {
  markActivity()
  kept = opened = true
  const choices = connected().filter(a => may(a, 'new'))
  if (choices.length === 1) fresh(choices[0])
  else openPanel('add')
}
