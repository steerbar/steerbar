'use strict'
/* Steerbar · cómo se pinta la tarjeta */

/* ---------- Dibujo ---------- */

const ready = () => performance.now() - shownAt > CLICK_GUARD
const copy = id => $(id).content.firstElementChild.cloneNode(true)
const icon = name => { const s = copy('t-icon'); s.firstElementChild.setAttribute('href', '#i-' + name); return s }

function button(text, cls, fn) {
  const b = el('button', cls, text)
  b.type = 'button'
  b.onclick = e => { e.stopPropagation(); if (ready()) fn(e) }
  return b
}

/* Lo que no se lee en el comando ni en el cambio, y también decide qué hace */
const ALSO = {
  replace_all: 'Cambia todas las veces que sale en el archivo',
  run_in_background: 'Se queda en marcha en segundo plano',
  dangerouslyDisableSandbox: 'Se ejecuta sin aislamiento (sandbox)',
}

/* Un carácter puede no verse, o dar la vuelta a lo que se lee: con ellos, un comando parece otro.
   Se marcan por su número. Los saltos de línea y los emojis que van unidos son lo de siempre. */
const UNSEEN = /\r\n|\p{Extended_Pictographic}[\ufe0f\p{Emoji_Modifier}]?\u200d|[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\u034f\u115f\u1160\u17b4\u17b5\u2800\u3164\uffa0]/gu
const usual = c => c === '\n' || c === '\t' || c === '\r\n' || /.\u200d/u.test(c)
const plainly = text => String(text ?? '').replace(UNSEEN, c => usual(c) ? c : '‹U+' + c.codePointAt(0).toString(16).toUpperCase().padStart(4, '0') + '›')

/* Lo que en un permiso ya se dice encima, y lo que en cada herramienta no cambia qué hace */
const TOLD = ['description', ...Object.keys(ALSO)], SHELL = [...TOLD, 'timeout']
const EXTRA = { Bash: SHELL, PowerShell: SHELL, WebFetch: ['prompt'], Edit: ['replace_all'] }
const about = i => typeof i.description === 'string' ? i.description : ''

/* Lo que se va a aprobar se enseña entero, no un resumen. Si una herramienta lleva algo más que lo
   que aquí se conoce, también sale: en qué ordenador se ejecuta importa tanto como el comando.
   Con `above` va en un permiso, debajo de su explicación. */
function commandBox({ tool, input: i, kind }, above = false) {
  const box = el('div', 'cmd' + (kind === 'plan' ? ' words plan' : '')), told = new Set([...(above ? TOLD : []), ...(EXTRA[tool] ?? [])])
  if (i.description && !about(i)) told.delete('description')
  const say = name => { told.add(name); return plainly(i[name]) }
  const lines = (name, cls) => { for (const line of say(name).split('\n')) box.append(el('div', cls, (cls === 'out' ? '− ' : '+ ') + line)) }
  if (kind === 'plan') { box.append(rich(say('plan'))); return box }
  if (tool === 'Edit') { box.append(el('b', '', say('file_path'))); lines('old_string', 'out'); lines('new_string', 'in') }
  else if (tool === 'Write') { box.append(el('b', '', say('file_path'))); lines('content', 'in') }
  else if (tool === 'WebFetch') box.append(say('url'))
  else if (i.command != null) box.append(say('command'))
  const rest = Object.entries(i).filter(([k]) => !told.has(k)).map(([k, v]) => plainly(k + ': ' + (typeof v === 'string' ? v : JSON.stringify(v, null, 1))))
  if (rest.length) box.append((box.firstChild ? '\n\n' : '') + rest.join('\n'))
  return box
}

/* Título de un aviso que espera respuesta; si lo pide un subagente, dice cuál */
function heading(n, text, count = '') {
  const what = el('p', 'what'), agent = n.request.agent && sessions.get(n.session)?.agents.find(x => x.id === n.request.agent)
  what.append(el('span', 'more', count), text)
  return agent && !n.separate ? [what, el('p', 'about', 'Lo pide el subagente «' + agent.name + '»')] : [what]
}

function permissionBox(n) {
  const r = n.request, plan = r.kind === 'plan', box = el('div'), buttons = el('div', 'acts')
  // «Siempre» guarda una regla: se ve cuál desde el principio y hay que mantenerlo pulsado
  const rules = plan ? [] : (r.rules ?? []).map(x => x.toolName + (x.ruleContent ? '(' + x.ruleContent + ')' : ''))
  const what = plan ? 'Te propone un plan' : ASKS[r.tool] ?? 'Quiere usar «' + brief(r.tool, r.input) + '»', from = mcp(r.tool)?.[1].replaceAll('_', ' ')
  box.append(...heading(n, plainly(what)))
  if (from && !what.endsWith('(' + from + ')»')) box.append(el('p', 'about', 'Es una herramienta de «' + plainly(from) + '»'))
  if (!plan && about(r.input)) box.append(el('p', 'about', plainly(about(r.input))))
  for (const k in ALSO) if (r.input[k]) box.append(el('p', 'about', ALSO[k]))
  // Con un plan, Claude puede pedir de paso que luego no le haga falta preguntar por algunas cosas
  const later = plan && Array.isArray(r.input.allowedPrompts) ? r.input.allowedPrompts.map(x => plainly(x?.prompt)).filter(Boolean) : []
  if (later.length) box.append(el('p', 'about', 'Si lo apruebas, después podrá sin preguntar: ' + later.join(', ')))
  const command = commandBox(r, true)
  if (command.textContent.includes('‹U+')) box.append(el('p', 'about', 'Lleva caracteres que no se ven. Son los que van entre ‹ y ›.'))
  box.append(command, buttons)
  buttons.append(button(plan ? 'Aprobar' : actions.once.label, 'yes', e => decide(n, 'once', e)))
  if (rules.length) {
    const always = button(actions.always.label, 'always', () => {}), fill = el('span', 'fill')
    fill.ariaHidden = 'true'
    fill.append(el('span', '', actions.always.label))
    always.append(fill)
    Move.hold(always, fill, () => ready() && !n.sending && (n.separate ? panel === 'approvals' && selectedRequest() === n && box.isConnected && !box.inert : n === topNotice(app)), e => decide(n, 'always', e))
    buttons.append(always)
    const hint = el('p', 'hint', 'Mantén pulsado «Siempre» y no volverá a preguntar en este proyecto por: ')
    rules.forEach((rule, i) => hint.append(i ? ', ' : '', el('code', '', plainly(rule))))
    box.append(hint)
  }
  buttons.append(button(plan ? 'Seguir planeando' : actions.deny.label, 'deny', e => decide(n, 'deny', e)))
  if (r.app) box.append(button('Contestar en ' + APPS[appOf(r)].name, 'link', () => leave(n)))
  if (n.error) box.append(el('p', 'hint error', n.error))
  return box
}

function questionBox(n) {
  const list = n.request.input.questions, q = list[n.step], many = q.multiSelect, picks = n.picks[n.step] ??= new Set()
  const box = el('div', many ? 'many' : ''), next = button(n.step + 1 < list.length ? 'Siguiente' : 'Enviar', 'next', () => answerStep(n, [...picks].join(', ')))
  box.append(...heading(n, q.question, list.length > 1 ? `${n.step + 1} de ${list.length}` : ''))
  const options = (q.options ?? []).map(o => {
    const b = copy('t-option')
    b.querySelector('b').textContent = o.label
    if (o.description) b.append(el('small', '', o.description))
    b.onclick = e => {
      e.stopPropagation()
      if (!ready() || n.sending || box.classList.contains('answered')) return
      if (!many) picks.clear()
      if (!picks.delete(o.label)) picks.add(o.label)
      show()
      if (many) return
      box.classList.add('answered')
      const step = n.step
      setTimeout(() => { if (n.step === step && !n.sending) answerStep(n, o.label) }, 320)      // que se vea cuál has elegido
    }
    return b
  })
  const show = () => { options.forEach((b, i) => { b.ariaPressed = String(b.classList.toggle('picked', picks.has(q.options[i].label))) }); next.disabled = !picks.size }
  show()
  box.append(...options)
  if (many) box.append(next)
  if (n.step) box.append(button('Volver a la anterior', 'link', () => { n.step--; refresh() }))
  else if (n.request.loose) box.append(button('Ahora no', 'link', () => settle(n, {})))
  if (n.error) box.append(el('p', 'hint error', n.error))
  return box
}

/* Claude pregunta en una ventana suya, y desde aquí no se puede contestar */
function elsewhereBox(n) {
  const box = el('div'), row = el('div', 'elsewhere'), words = el('div')
  words.append(el('p', 'what', 'Contéstale en ' + APPS[appOfId(n.session)].name), el('p', 'hint', n.text + ' Desde aquí no se puede responder.'))
  row.append(icon('window'), words)
  box.append(row)
  for (const q of (n.type === 'question' && sessions.get(n.session)?.asking) || []) {
    const ask = el('div', 'asks')
    ask.append(el('p', '', q.question))
    for (const o of q.options) ask.append(el('span', '', o.label))
    box.append(ask)
  }
  box.title = 'Pulsa para quitar este aviso'
  box.onclick = () => { if (ready()) { dropNotices(app, x => x === n); refresh() } }
  return box
}

function sentBox(n) {
  const box = el('div'), one = copy('t-sent')
  one.querySelector('span').textContent = n.text
  drawSent(one, n)
  box.append(one)
  return box
}
function drawSent(one, n) {
  one.classList.toggle('delivered', n.status === 'delivered')
  one.classList.toggle('refused', n.status === 'refused')
  one.querySelector('.hint').textContent = { delivered: 'Entregado', refused: n.reason }[n.status] ?? 'En cola: le llega ' + arrival(sessions.get(sent.get(n.message)?.session))
}
/* Claude lee los mensajes entre un paso y otro; ChatGPT, al terminar el turno. De los demás no se sabe */
const arrival = s => (s?.app === 'claude' ? 'en su próximo paso' : s?.status === 'idle' ? 'en unos segundos' : s?.app === 'chatgpt' ? 'cuando acabe este turno' : 'en cuanto pueda')

/* Por qué no hay nada que enseñar y qué se puede hacer: título, explicación y botón */
function nothing(s) {
  const { id, name, own } = APPS[app]
  if (offline) return ['Sin conexión con Steerbar', offline]
  if ((awaitingSnapshot || s?.stale) && !topNotice(app)) return ['Empezando…', '', 'loading']
  if (s) return null
  if (panel === 'setup') return ['Esto es Steerbar', 'Aquí ves en directo lo que hacen tus agentes, y les contestas sin salir de lo que estés haciendo.']
  if (devices && !connected().length) return ['Bienvenido a Steerbar', 'Abre Claude o ChatGPT para detectar tus sesiones.', 'Configurar', preferences.welcomed ? 'add' : 'setup']
  if ((viewOf(app).mode || viewOf(app).project) && state[app].pinned !== NEW) return ['No hay sesiones en esta vista', 'Cambia el filtro o elige una conversación para fijarla.', 'Ver conversaciones', 'sessions']
  if (state[app].pinned === NEW && expected?.app === app) return ['Empezando la conversación', 'Tu mensaje va camino de ' + name + '. En unos segundos saldrá aquí.']
  if (state[app].pinned === NEW) return ['Conversación nueva', !own ? 'Escribe abajo el primer mensaje.' : id === 'chatgpt' ? 'Escribe abajo el primer mensaje. Se abre en la ventana de ChatGPT, sin ponerse delante.' : 'Escribe abajo qué quieres que haga. Se abre en la ventana de Claude, sin ponerse delante, y con la carpeta que tenga puesta allí.']
  if (ofApp(app).some(s => hiddenTabs.has(app + keyOf(s)))) return ['Pestañas ocultas', 'Elige una conversación para volver a verla.', 'Ver conversaciones', 'sessions']
  if (!own) return idleAgent(app)
  if (id === 'chatgpt') return ['Todavía no hay ninguna conversación', 'Abre la ventana de ChatGPT y escríbele algo: su chat normal, como Instant, se lee de ahí. Las de Codex que corren en tu PC salen solas.']
  if (plugin === 'missing') return ['Claude no está conectado', 'Steerbar copia un plugin en tu carpeta de Claude Code. No cambia nada más.', 'Conectar Claude']
  if (plugin === 'old') return ['Hay que actualizar la conexión', 'El plugin que tiene Claude es de una versión anterior de Steerbar.', 'Actualizar la conexión']
  return ['Todavía no hay ninguna sesión', 'Escribe algo en la pestaña Code de Claude, o en Claude Code, y aparecerá aquí.']
}
function nothingBox([title, text, action, target]) {
  const box = el('div', 'nothing')
  if (action === 'loading') {
    box.classList.add('loading')
    box.append(el('p', 'what', title), el('i'), el('i'), el('i'))
    return box
  }
  box.append(el('p', 'what', title), el('p', '', text))
  if (action) box.append(button(action, 'wide', () => {
    if (target === NEW) fresh(app)
    else if (target === 'plugin') showPlugin(APPS[app].id)
    else if (target) openPanel(target)
    else connect(true)
  }))
  if (pluginError) box.append(el('p', 'hint error', pluginError))
  return box
}

/* Con `same` es el mismo aviso redibujado, y no hace falta despedir al anterior */
function showBox(block, box, same) {
  if (block.hidden || same) block.replaceChildren(box)
  else Move.swap(block, box)
  block.hidden = false
}

/* Lo que espera una respuesta tuya o, si no hay nada, tu último mensaje */
function drawNotice(n) {
  const old = msg.hidden ? null : msg.notice
  msg.notice = { id: n.id, step: n.step }
  if (n.type === 'ack') {
    if (n.message) return showBox(msg, sentBox(n))
    const box = el('div')
    box.append(el('p', 'hint' + (n.bad ? ' error' : ''), n.text))
    return showBox(msg, box)
  }
  const box = !n.canReply ? elsewhereBox(n) : n.type === 'question' ? questionBox(n) : permissionBox(n)
  if (n.canReply && old?.id === n.id && old.step !== n.step) Move.turn(msg, box, n.step < old.step)
  else showBox(msg, box, old?.id === n.id)
}

/* Lo que dice el agente mientras trabaja y, al terminar, el principio de su respuesta */
function drawSaid(n, text, other) {
  const said = $('said')
  if (said.hidden || said.notice !== n) {      // el mismo texto que crece conserva su caja
    const more = button('Ver entera', 'link', () => { const s = sessions.get(n.session); if (s && s !== shown(app)) go(app, keyOf(s)); openPanel('final') })
    const words = el('div', 'words'), box = n.type === 'done' ? el('div') : el('div', 'speech')
    if (n.type === 'done') {
      const one = copy('t-done'), tell = one.querySelector('.tell')
      one.querySelector('.seal').classList.add(n.bad ? 'wrong' : 'good')
      tell.append(el('p', 'what', n.refused ? APPS[app].name + ' ha preferido no seguir' : n.bad ? 'Se ha parado por un error' : 'Listo'))
      if (other) tell.append(el('p', 'about', other))
      const hide = button('Ocultar', 'link quiet', () => {
        hiddenFinals.add(sessions.get(n.session)?.turn?.id)
        if (glow?.session === n.session) glow = null
        dropNotices(app, x => x.type === 'done' && x.session === n.session)
        refresh()
      })
      const links = el('div', 'links')
      links.append(more, hide)
      tell.append(words, links)
      box.append(one)
    } else box.append(words, more)
    showBox(said, box)
    said.notice = n
  }
  const box = said.lastElementChild, words = box.querySelector('.words')
  words.replaceChildren(rich(text))
  const long = words.scrollHeight > words.clientHeight + 4
  words.classList.toggle('cut', long)
  box.querySelector('.link').hidden = !long
}

/* La última en grande; con varias, una tira para elegir */
function drawShot(n) {
  const box = el('div'), strip = el('div', 'strip')
  const pick = k => {
    const { img } = n.shots[k]
    box.querySelector('.shot-big')?.remove()
    img.className = 'shot-big'
    img.alt = 'Captura'
    img.onclick = () => openPanel('shots')
    box.prepend(img)
    ;[...strip.children].forEach((b, i) => b.classList.toggle('on', i === k))
  }
  if (n.shots.length > 1) {
    n.shots.forEach(({ img }, k) => {
      const b = button('', '', () => pick(k)), small = el('img')
      small.src = img.src
      small.alt = 'Ver la captura ' + (k + 1)
      b.append(small)
      strip.append(b)
    })
    box.append(strip)
  }
  pick(n.shots.length - 1)
  showBox($('shot'), box)
}

const TASK = { completed: 'done', in_progress: 'now' }
const TOOL = { ok: ['done'], error: ['bad', 'falló'], denied: ['no', 'denegado'], stopped: ['no', 'parado'] }

/* El plan de Claude. Si no lleva ninguno, sus últimas acciones, menos la que espera tu permiso. */
function rowsOf(s) {
  if (!s) return []
  if (s.tasks.length) return s.tasks.map(t => ({ id: 't' + t.id, text: t.subject, state: TASK[t.status] ?? 'todo' }))
  const wait = state[appOf(s)].notices.map(n => n.request).filter(r => r?.session === s.id)
  const asks = t => wait.some(r => r.id === t.id || (r.app && !r.agent && !t.end))
  return s.tools.filter(t => !t.agent && t.turn === s.turn?.id && !HIDDEN.test(t.name) && !asks(t)).slice(-5).map(t => {
    const [look, note = t.end - t.at >= 1000 ? clock(t.end - t.at) : ''] = t.end ? TOOL[t.status] ?? TOOL.ok : ['now', '']
    return { id: t.id, text: brief(t.name, t.input), state: look, note, pick: { id: t.id, name: t.name, input: t.input, end: t.end, status: t.status } }
  })
}

/* Las filas se quedan con el sitio que dejan los avisos: si no caben todas se ven las de
   alrededor de la que está en marcha, y la cuenta de arriba dice el resto. Si ni así cabe, el
   comando se encoge y se mueve por dentro. */
let listed = ''
function drawRows(s, rows, waiting) {
  const ul = $('tasks'), key = [app, s?.id, !!s?.tasks.length].join(), soft = msg.hidden ? !$('said').hidden && $('said').querySelector('.words') : msg.querySelector('.cmd')
  if (soft) soft.style.maxHeight = ''
  const all = parseFloat(getComputedStyle(stage).maxHeight) || innerHeight - 52
  const room = all - $('tabs').offsetHeight - $('lower').offsetHeight - 8 - (panel ? 208 : 0) - (core.offsetHeight - ul.offsetHeight)
  const tight = rows.length > 7 || rows.length * 29 + 34 > room
  const fit = clamp(Math.floor((room - 34) / (tight ? 25 : 29)), waiting ? 0 : 1, rows.length)
  if (soft && room < 14) soft.style.maxHeight = Math.max(64, soft.offsetHeight + room - 14) + 'px'
  ul.classList.toggle('tight', tight)
  const now = rows.findIndex(r => r.state === 'now' || r.state === 'todo')
  const from = s?.tasks.length ? clamp(now < 0 ? rows.length : now - 1, 0, rows.length - fit) : rows.length - fit
  const shownRows = rows.slice(from, from + fit)
  const wait = Move.list(ul, shownRows, () => copy('t-row'), key !== listed)
  for (const r of shownRows) if (r.pick) {
    const li = [...ul.children].find(x => x.dataset.id === r.id)
    if (li) li.onclick = () => { if (!ready()) return; picked = r.pick; openPanel('step') }
  }
  listed = key
  if (wait) setTimeout(() => { drawn.tasks = ''; refresh() }, wait)
}

function drawHead(s) {
  $('project').replaceChildren(el('span', '', s ? called(s) : ''))
  $('project').title = s ? ['Cambiar de sesión', called(s), !scratch(s) && s.project, s.cwd].filter(Boolean).join('\n') : ''
  // Un hilo de Claude puede tener parte del plan recogida: entonces no se sabe la cuenta
  $('count').textContent = s?.tasks.length && !s.more ? s.tasks.filter(t => t.status === 'completed').length + '/' + s.tasks.length : ''
}

/* Una marca por sesión, y su color dice cómo va */
const awaits = s => s.status === 'waiting' || state[appOf(s)].notices.some(n => needsReply(n) && n.session === s.id)
const markOf = s => (!s.online ? '' : awaits(s) ? 'wait' : s.status === 'busy' ? 'busy' : s.turn?.end && s.turn.reason === 'answer' ? 'done' : '')

/* Redibuja una zona solo si ha cambiado lo que enseña */
const drawn = {}
function once(zone, data, draw) {
  const sig = JSON.stringify(data) ?? ''
  if (drawn[zone] === sig) return
  drawn[zone] = sig
  draw()
}

let lit = '', waking = 0
function render() {
  if (stage.hidden) return       // oculta no se puede medir; al volver se dibuja lo que haya
  if (panel === 'approvals' && !separateRequests().length) openPanel('')
  syncApps()
  presentResult()
  updateRest()
  stage.classList.toggle('ready', resting)
  $('quick').hidden = !resting
  dress(stage, app)
  stage.classList.toggle('presenting', !!result)
  // Para medir las filas se necesita el alto de la tarjeta, no los 56 px del icono.
  stage.classList.toggle('closed', !kept || resting)
  const st = state[app], s = shown(app), top = topNotice(app), none = nothing(s), up = stage.classList.contains('arriba')
  if (s) unseen.delete(s.id)
  const find = type => st.notices.findLast(n => n.type === type && (type === 'done' ? showsDone(n, s) : n.session === s?.id))
  const note = top ?? st.notices.find(n => n.type === 'ack' && (!n.session || n.session === (s?.id ?? NEW))), quiet = top || none
  const said = quiet ? undefined : find('done') ?? find('live'), image = quiet ? undefined : find('image')

  const id = top ? top.id + '/' + top.step : ''
  if (id !== shownId) {
    // Un aviso nuevo duerme medio segundo; la pregunta siguiente del mismo, la mitad
    const same = !!top && shownId.startsWith(top.id + '/')
    shownId = id
    shownAt = performance.now() - (same ? 250 : 0)
    if (!same) {
      clearTimeout(waking)
      msg.classList.remove('awake')
      if (top) waking = setTimeout(() => msg.classList.add('awake'), CLICK_GUARD)
    }
  }

  /* Lo que cambia el alto de la tarjeta se hace todo junto, para que se mueva una sola vez */
  const changes = [], rows = none ? [] : rowsOf(s)
  // La ventana de Claude ya resume su último paso en la línea de estado.
  // Al recuperar una sesión no debe aparecer dos veces el mismo «Ejecutando…».
  const last = rows.at(-1)
  if (last?.pick?.name === 'Paso' && last.state === 'now' && last.text === statusOf(s)[0]) rows.pop()
  stage.setAttribute('aria-busy', String(none?.[2] === 'loading'))
  const zone = (name, data, draw) => once(name, data, () => changes.push([name, draw]))
  zone('none', !!none, () => core.classList.toggle('none', !!none))
  zone('head', s && [s.id, called(s), s.project, s.cwd, s.more, s.tasks.map(t => t.status)], () => drawHead(s))
  zone('msg', none ? [none, pluginError] : note && [note.id, note.message, note.step, note.failed, note.message ? note.status === 'refused' : note.text, note.bad], () => { none ? showBox(msg, nothingBox(none)) : note ? drawNotice(note) : (msg.hidden = true) })
  const speaker = said && sessions.get(said.session), other = speaker && speaker !== s ? called(speaker) : ''
  const text = !said ? '' : said.type === 'done' ? said.text : speaker.text.slice(speaker.textFrom)
  zone('said', said && [said.type, said.session, said.turn, text, other], () => { said ? drawSaid(said, text, other) : ($('said').hidden = true) })
  zone('shot', image && [image.session, image.shots.map(x => x.id)], () => { image ? drawShot(image) : ($('shot').hidden = true) })
  zone('tasks', [kept, app, s?.id, rows, !!panel, !!top, up, innerHeight], () => {})
  if (changes.length) {
    const calm = changes.every(([name]) => name === 'tasks' || name === 'head')
    Move.grow(stage, () => { for (const [, draw] of changes) draw(); drawRows(s, rows, !!top) }, { timing: calm ? Move.PUSH : undefined, landing, done: shape })
    const bubble = note?.from && !none && msg.querySelector('.bubble')
    if (bubble) Move.fly(bubble, note.from, $('air'))
    const seal = $('said').querySelector('.seal:not(.drawn)')
    if (seal && said) Move.seal(seal)
  }
  landing = null
  for (const n of st.notices) if (n.from) n.from = null
  if (note?.message && !none) drawSent(msg.lastElementChild.firstElementChild, note)
  const more = top && !(top.request?.input.questions?.length > 1) && msg.lastElementChild.querySelector('.more'), waiting = st.notices.filter(n => needsReply(n) && !n.later && !n.separate).length, turn = waiting > 1 ? '1 de ' + waiting : ''
  if (more && more.textContent !== turn) more.textContent = turn

  /* El borde se enciende si espera algo de ti o si ha terminado. La luz solo da la vuelta si no
     estabas mirando. */
  const edge = top ? { id: top.id, color: types[top.type].accent } : glow
  if ((edge?.id ?? '') !== lit) {
    lit = edge?.id ?? ''
    core.classList.toggle('keep', !!edge)
    if (edge) { core.style.setProperty('--light', edge.color); if (!opened && front !== APPS[app].id) Move.light(core) }
  }
  const starting = here() === NEW
  core.classList.toggle('starting', starting)
  const unfold = !resting && (opened || (!!panel && !result) || starting)
  const fold = Flow.beforeRail(stage, unfold, buttonOf(app))
  stage.classList.toggle('open', unfold)
  if (!kept || none || !stage.classList.contains('open')) contextMenu(false)
  $('face').setAttribute('aria-expanded', String(stage.classList.contains('open')))

  if (!none) {
    const [words, tone, live] = statusOf(s)
    $('foot').dataset.tone = tone
    $('status').title = words
    Move.phrase($('status'), words, live)
    // Un punto del plan a medias solo gira si Claude está trabajando
    $('tasks').classList.toggle('still', !s?.online || s.status === 'idle' || (s.status === 'waiting' && s.tasks.length > 0))
  }
  renderTime()

  const limit = pressing(app), used = limit?.percentUsed, share = Math.round(used ?? 0), week = limit?.kind === 'seven_day'
  $('spent').hidden = $('used').hidden = used == null
  $('spent').title = week ? 'Uso de tu límite semanal' : 'Uso de tu sesión de 5 horas'
  $('spent').ariaLabel = share + (week ? ' % de tu límite semanal' : ' % de tu sesión de 5 horas')
  $('spent').lastElementChild.textContent = week ? 'de la semana' : 'de 5 h'
  $('used').style.transform = `scaleX(${clamp(share / 100, 0, 1)})`
  $('foot').classList.toggle('high', used >= 80 && used < 95)
  $('foot').classList.toggle('full', used >= 95)
  Move.roll($('spent').firstElementChild, share)

  const agents = s?.agents.filter(x => !x.end && !x.review).length ?? 0
  // Hay agentes que no dicen cuánto llevan: mejor sin número que un cero que no es verdad
  const filled = s?.context?.percent, context = filled == null && s ? '' : Math.round(filled ?? 0)
  Move.dots($('agents').firstElementChild, Math.min(6, agents))
  Move.roll($('agents').lastElementChild, agents)
  $('agents').ariaLabel = 'Subagentes: ' + agents
  $('arc').style.strokeDasharray = (context || 0) + ' 100'
  Move.roll($('usage').lastElementChild, context)
  $('usage').ariaLabel = 'Rendimiento' + (context === '' ? '' : '. Contexto: ' + context + ' %')

  const pictures = s?.images ?? []
  once('pile', pictures.map(i => i.id), () => {
    const [photo, pile, num] = $('shots').children
    photo.toggleAttribute('hidden', pictures.length > 0)
    num.hidden = !pictures.length
    Move.roll(num, pictures.length)
    $('shots').ariaLabel = 'Capturas: ' + pictures.length
    pile.replaceChildren(...pictures.slice(-3).map(p => { const img = el('img'); img.alt = ''; urlOf(p.id).then(url => { img.src = url }); return img }))
  })

  // A un agente que solo se puede mirar también se le contesta si pide permiso o pregunta algo
  const open = takesText(top) || (starting ? may(app, 'new') : !!s?.online && may(app, 'write'))
  input.placeholder = talk.on ? (talk.ending ? 'Un momento…' : 'Te escucho…') : !takesText(top) ? (may(app, starting ? 'new' : 'write') ? 'Escribe a ' + APPS[app].name + '…' : 'Aquí solo se puede mirar') : top.type === 'question' ? 'Otra respuesta…' : top.request.kind === 'plan' ? 'Di qué cambiarías…' : 'Deniega y di qué hacer…'
  input.disabled = $('dictate').disabled = !open
  drawTabs()
  renderPanel()
  Flow.afterRail(fold)
  const tone = top ? (top.type === 'question' ? 'ask' : 'wait') : none ? '' : $('foot').dataset.tone
  Flow.status(core, s?.id, tone, !!s?.online && !s.stale && kept && !resting && !offline)
  shape()
}

let queued = false
function refresh() {
  if (queued) return
  queued = true
  requestAnimationFrame(() => { queued = false; render() })
}
addEventListener('resize', refresh)

function renderTime() {
  const turn = shown(app)?.turn
  $('time').textContent = turn?.at ? clock((turn.end || Date.now()) - turn.at) : ''
  for (const e of scroll.querySelectorAll('[data-since]')) e.textContent = clock(Date.now() - e.dataset.since)
}
setInterval(renderTime, 1000)
