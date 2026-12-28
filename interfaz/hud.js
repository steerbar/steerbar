'use strict'
/* Steerbar · lo que tocas, y el arranque */

/* ---------- Lo que tocas ---------- */

/* Lo escrito responde al aviso que había al empezar a escribir, y va a la sesión que se veía
   entonces, aunque después lleguen otros avisos. */
function aim() {
  const n = topNotice(app)
  Object.assign(state[app], { draftFor: takesText(n) ? n.id : '', draftSession: shown(app)?.id ?? '' })
}
input.addEventListener('input', () => {
  const st = state[app]
  if (!input.value) Object.assign(st, { draftFor: '', draftSession: '' })
  else if (!st.draft && !talk.on) aim()
  st.draft = input.value
  refresh()
})

$('chat').addEventListener('submit', e => {
  e.preventDefault()
  const st = state[app], text = input.value.trim(), from = input.getBoundingClientRect()
  // En la ventana, Enter manda el mensaje y te devuelve a lo que estabas haciendo
  if (shell) input.blur()
  if (!text) return
  const n = st.notices.find(x => needsReply(x) && x.id === st.draftFor), target = st.draftSession || shown(app)?.id
  replying = false
  input.value = st.draft = ''
  Object.assign(st, { draftFor: '', draftSession: '' })
  if (!n && here() === NEW) { begin(app, text, from); Move.launch($('chat').querySelector('svg')) }
  else if (!n) { dropNotices(app, x => x.type === 'done' && x.session === target); message(target, text, from); Move.launch($('chat').querySelector('svg')) }
  else if (n.type === 'question') answerStep(n, text)
  else decide(n, 'deny', null, text)
  refresh()
})

$('quick').onclick = quickCreate
$('approvals').onclick = () => { if (separateRequests().length) openPanel('approvals') }
$('face').oncontextmenu = e => {
  if (e.shiftKey) return
  e.preventDefault()
  markActivity()
  kept = opened = true
  openPanel('options')
}
$('face').onclick = () => {
  if (resting) { markActivity(); kept = opened = true; return refresh() }
  if (!kept && devices && connected().length <= 1) {
    kept = opened = true
    if (connected().length) visit(connected()[0])
    else openPanel(preferences.welcomed ? 'add' : 'setup')
    return
  }
  // La cara es el interruptor del icono: si la barra está abierta, se recoge a la cara;
  // si no, se abre. Antes solo se recogía cuando `kept` estaba activo, así que sin
  // proveedor clicar la cara nunca minimizaba.
  if (kept || opened) { minimizeIcon(); return }
  opened = true; refresh()
}
async function showAgent(a, s = shown(a)) {
  if (!shell || !APPS[a].own) return
  const r = await api('/ui/shell', { action: 'agent', provider: APPS[a].id, session: s?.id ?? '' })
  if (!r.ok) {
    agentMessage = r.reason
    openPanel('agentError')
  }
}
let agentMessage = '', appClick = 0
panels.agentError = { title: () => tr('app.open'), data: () => agentMessage, draw: () => [el('p', 'hint', agentMessage)] }
/* El botón de un agente: un clic lo elige y, si ya lo estabas viendo, abre sus conversaciones. Dos
   traen su ventana, si la tiene; por eso entonces el primero espera a ver si llega otro. */
function wire(a) {
  const b = buttonOf(a), { own, color } = APPS[a]
  b.style.setProperty('--own', color)
  b.onclick = e => {
    clearTimeout(appClick)
    if (shell && own && e.detail > 1) return
    if (!kept) { kept = true; visit(a); return }
    if (a !== app) return visit(a)
    if (!shell || !own || !e.detail) return openPanel('sessions')
    const before = panel
    appClick = setTimeout(() => { if (kept && app === a && panel === before) openPanel('sessions') }, 310)
  }
  if (own) b.ondblclick = () => { clearTimeout(appClick); showAgent(a) }
  b.oncontextmenu = e => {
    if (e.shiftKey) return
    e.preventDefault()
    clearTimeout(appClick)
    kept = opened = true
    if (a !== app) visit(a)
    openPanel('filters')
  }
}
APPS.forEach((_, a) => wire(a))
$('add').onclick = () => openPanel('add')
$('others').onclick = $('project').onclick = () => openPanel('sessions')
$('agents').onclick = () => openPanel('agents')
$('usage').onclick = () => openPanel('usage')
$('shots').onclick = () => openPanel('shots')
let crop = null, cropId = 0, cropProvider = null
panels.cropped = {
  title: () => crop?.error ? tr('crop.title') : tr('crop.copied'),
  data: () => cropId,
  draw() {
    if (crop.error) return [el('p', 'error', explain(crop.error))]
    const { w, h, width, height, pixels } = crop
    const note = el('p', 'hint', tr('crop.paste', { width: String(width), height: String(height) }))
    if (Number.isFinite(crop.readyMs) && Number.isFinite(crop.copyMs)) {
      note.title = tr('crop.duration', { ready: crop.readyMs, copy: crop.copyMs })
    }
    const actions = [note]
    const a = crop.provider
    if (shell && APPS[a]?.own) actions.push(button(tr('crop.open', { app: APPS[a].name }), 'link', () => showAgent(a)))
    if (!pixels?.length) return actions
    const canvas = el('canvas', 'crop-preview')
    canvas.title = note.title
    canvas.width = w
    canvas.height = h
    const ctx = canvas.getContext('2d')
    const image = ctx.createImageData(w, h)
    for (let i = 0; i < pixels.length; i++) {
      const rgb = pixels[i], at = i * 4
      image.data[at] = rgb >> 16 & 255
      image.data[at + 1] = rgb >> 8 & 255
      image.data[at + 2] = rgb & 255
      image.data[at + 3] = 255
    }
    ctx.putImageData(image, 0, 0)
    return [canvas, ...actions]
  }
}
function previewCrop(detail) {
  const provider = cropProvider
  cropProvider = null
  if (detail.cancelled || result || state.some(st => st.notices.some(needsReply))) return
  crop = { ...detail, provider }
  cropId++
  if (panel !== 'cropped') openPanel('cropped')
  else refresh()
}
document.addEventListener('cropped', e => previewCrop(e.detail))
$('shots').oncontextmenu = async e => {
  if (!shell || e.shiftKey) return
  e.preventDefault()
  if (cropProvider !== null) return
  cropProvider = app
  const r = await api('/ui/shell', { action: 'snip' })
  if (!r.ok) previewCrop({ error: r.reason })
}
$('final').onclick = () => openPanel('final')
/* La X del panel solo cierra el panel: «ver entera» y dictado no minimizan.
   La que minimiza a la cara es la X de la barra vertical (`#hide`), abajo. */
function minimizeIcon() { contextMenu(false); leaveResult(); input.blur(); opened = false; kept = false; panel = ''; refresh() }
$('close').onclick = () => openPanel('')
$('dictate').onclick = () => { input.focus(); if (shell) window_('dictate'); else openPanel('dictate') }
$('hide').onclick = e => { e.stopPropagation(); minimizeIcon() }
document.addEventListener('click', () => { if (stage.hidden) { stage.hidden = false; refresh() } })
/* Pulsar un botón no te saca del cuadro de texto */
stage.addEventListener('mousedown', e => { if (e.target.closest('button')) e.preventDefault() })
document.addEventListener('contextmenu', e => { if (shell && e.target !== input && getSelection().isCollapsed) e.preventDefault() })
/* La ventana solo coge el foco mientras escribes */
function releaseTypingFocus() {
  // Al cambiar de campo o repintar una solicitud el foco pasa por el body.
  setTimeout(() => {
    if (!document.activeElement?.matches('input, textarea')) window_('blur')
  }, 0)
}
input.addEventListener('pointerdown', () => window_('focus'))
input.addEventListener('blur', () => {
  releaseTypingFocus()
  if (replying) { replying = false; queueMicrotask(refresh) }
})
input.addEventListener('keydown', e => {
  if (e.key === 'Escape') input.blur()
  if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); $('chat').requestSubmit() }
})
stage.addEventListener('keydown', e => { if (e.key === 'Escape' && panel && e.target !== input) openPanel('') })

stage.addEventListener('keydown', () => { lastActivity = Date.now() })
stage.addEventListener('pointerdown', () => { lastActivity = Date.now() })
setInterval(() => { updateRest(); explainUnlinked(app, shown(app)) }, 10000)
setInterval(() => { if (shell && !document.hidden) detectApps() }, 60000)
/* Cuando ya están todos los archivos: la primera foto del núcleo los necesita */
addEventListener('DOMContentLoaded', () => {
  if (key) listen()
  refresh()
  requestAnimationFrame(() => Move.warm(core))
})
