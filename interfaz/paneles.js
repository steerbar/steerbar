'use strict'
/* Steerbar · la isla de al lado: conversaciones, subagentes, rendimiento, capturas… */

/* ---------- Panel ---------- */

/* Una línea de un panel: marca, título, lo que va a la derecha y nota debajo. Con `fn` es un botón. */
function entry(mark, title, right, note, fn, cls = '') {
  const e = fn ? button('', 'entry ' + cls, fn) : el('div', 'entry ' + cls)
  e.append(mark ?? el('span'), el('b', '', title), right || el('span'))
  if (note) e.append(el('small', '', note))
  return e
}
const mark = look => el('i', 'mark ' + look)
/* Una que se pulsa y una que solo se lee. Las usan también partida.js y voz.js: con `on`, resaltada */
const item = (title, note, on, fn) => entry(null, title, null, note, fn, on ? 'bare on' : 'bare')
const line = (title, note) => entry(null, title, null, note, null, 'bare')

// Las solicitudes auxiliares se abren al elegir su pestaña. Nunca se cambia
// la sesión de escritura ni se usa su cuadro para contestarlas.
const separateRequests = () => state.flatMap(st => st.notices.filter(n => n.separate))
let requestChoice = ''
function selectedRequest() {
  const pending = separateRequests()
  return pending.find(n => n.id === requestChoice) ?? pending[0]
}
function requestSource(n) {
  const a = state.findIndex(st => st.notices.includes(n))
  const child = n.request.agent || n.session
  const owner = sessions.get(n.session) ?? ofApp(a).find(s => s.agents.some(x => x.id === child))
  const agent = owner?.agents.find(x => x.id === child)
  return [APPS[a].name, owner ? called(owner) : 'Sesión sin identificar', agent?.name || (n.request.agent && 'Subagente')].filter(Boolean).join(' · ')
}
function requestsPanel() {
  const list = separateRequests(), n = selectedRequest()
  if (!n) return []
  requestChoice = n.id
  const entries = []
  if (list.length > 1) {
    const nav = el('div', 'request-nav')
    for (const [i, other] of list.entries()) {
      const b = button(String(i + 1), '', () => { requestChoice = other.id; scroll.scrollTop = 0; refresh() })
      b.title = b.ariaLabel = requestSource(other)
      b.ariaPressed = String(other === n)
      nav.append(b)
    }
    entries.push(nav)
  }
  entries.push(el('p', 'request-source', requestSource(n)))
  const question = n.type === 'question'
  const box = question ? questionBox(n) : permissionBox(n)
  entries.push(box)
  let send
  if (question) {
    const old = document.activeElement
    const field = el('textarea', 'alias')
    field.dataset.request = n.id
    field.dataset.step = n.step
    field.disabled = !!n.sending
    field.onpointerdown = () => window_('focus')
    field.onblur = releaseTypingFocus
    field.placeholder = field.ariaLabel = 'Responder a esta pregunta'
    field.value = n.written?.[n.step] ?? ''
    field.oninput = () => { (n.written ??= [])[n.step] = field.value }
    send = button(n.step + 1 < n.request.input.questions.length ? 'Siguiente' : 'Enviar respuesta', 'link', () => {
      if (field.value.trim() && !n.sending) answerStep(n, field.value.trim())
    })
    send.disabled = true
    entries.push(field, send)
    // Llega otra solicitud mientras escribes en la misma pregunta.
    if (old?.dataset.request === n.id && old.dataset.step === field.dataset.step) {
      const start = old.selectionStart, end = old.selectionEnd
      queueMicrotask(() => {
        if (!field.isConnected || field.disabled) return
        field.focus({ preventScroll: true })
        field.setSelectionRange(start, end)
      })
    }
  }
  // El siguiente permiso puede quedar bajo el ratón al desaparecer el anterior.
  box.inert = true
  if (!n.sending) setTimeout(() => {
    if (box.isConnected && panel === 'approvals' && selectedRequest() === n && !n.sending) {
      box.inert = false
      if (send) send.disabled = false
      box.classList.add('awake')
    }
  }, CLICK_GUARD)
  else entries.push(el('p', 'hint', 'Esperando confirmación…'))
  return entries
}

/* Lo que se puede hacer desde ＋, después de empezar una conversación. Cada archivo añade lo suyo:
   `data` dice de qué depende y `draw`, sus líneas */
const offers = []
function newEntry(a) {
  const { id, name } = APPS[a]
  const [title, note] = {
    claude: ['Sesión nueva de Claude', 'Se abre en su ventana, sin ponerse delante'],
    chatgpt: ['Chat nuevo de ChatGPT', 'Como los de Instant. Se abre en su ventana'],
  }[id] ?? ['Conversación nueva de ' + name, 'Empieza al mandar el primer mensaje']
  return entry(id === 'chatgpt' ? icon('bolt') : iconOf(a), title, null, note, () => fresh(a))
}

/* Cada panel: `title`, `data` (si no cambia, no se redibuja), `draw` y, si hace falta pedir algo al
   abrirlo, `open`. Los de otros archivos se añaden aquí. */
let board = null, picked = null
const panels = {
  approvals: {
    title: () => 'Solicitudes pendientes · ' + separateRequests().length,
    data: () => {
      const n = selectedRequest()
      return [n?.id, n?.step, n?.sending, n?.failed, separateRequests().map(r => [r.id, requestSource(r)])]
    },
    draw: requestsPanel,
  },
  options: { title: () => 'Opciones', open: () => syncOptions(), data: () => [desktopOptions, preferences.width, preferences.idle, settingError, skinName()], draw: optionsPanel },
  personal: { title: () => 'Título y favoritos', data: () => [editingSession, sessions.has(editingSession)], draw: localPanel },
  filters: { title: () => 'Pestañas de ' + APPS[app].name, data: () => [viewOf(app), ofApp(app).map(s => s.project)], draw: filtersPanel },
  sessions: {
    title: () => 'Conversaciones',
    data: () => [here(), state[app].pinned, ofApp(app).map(s => [s.id, called(s), s.project, markOf(s), statusOf(s)])],
    draw() {
      const now = state[app].pinned && here(), list = ofApp(app).sort((x, y) => y.online - x.online || (y.turn?.at ?? 0) - (x.turn?.at ?? 0))
      return [
        ...viewTools(),
        entry(null, 'Automático', !now && icon('check'), 'La que trabaja o la que te necesita', () => go(app, '')),
        ...list.map(s => entry(mark(markOf(s)), called(s), now === keyOf(s) && icon('check'), [statusOf(s)[0], !scratch(s) && called(s) !== s.project && s.project].filter(Boolean).join(' · '), () => go(app, keyOf(s)))),
        el('div', 'muted', 'Clic derecho en una pestaña para cambiar su título o fijarla en Steerbar.'),
      ]
    },
  },
  agents: {
    title: () => 'Subagentes activos: ' + (shown(app)?.agents.filter(x => !x.end && !x.review).length ?? 0),
    data: () => shown(app)?.agents,
    draw() {
      const list = shown(app)?.agents ?? []
      if (!list.length) return [el('div', 'muted', 'Esta sesión no ha lanzado ninguno.')]
      const ended = { completed: 'Terminado', failed: 'Ha fallado', killed: 'Parado', stopped: 'Parado' }
      const reviews = list.filter(x => x.review)
      const entries = list.filter(x => !x.review).sort((x, y) => !!x.end - !!y.end || y.at - x.at).map(x => {
        const time = el('span', 'muted', clock((x.end || Date.now()) - x.at))
        if (!x.end) time.dataset.since = x.at
        return entry(copy('t-row').firstElementChild, x.name, time, x.end ? ended[x.status] ?? 'Terminado' : x.tool ? doing(x.tool.name, x.tool.input) : 'Trabajando', null, !x.end ? 'now' : x.status === 'failed' ? 'bad' : 'done')
      })
      if (reviews.length) {
        const active = reviews.filter(x => !x.end).length
        const note = active ? 'Revisión automática en curso' : reviews.length === 1 ? 'Revisión automática finalizada' : 'Revisiones automáticas finalizadas'
        entries.push(entry(mark(active ? 'busy' : ''), 'Guardian', el('span', 'muted', String(reviews.length)), note))
      }
      return entries
    },
  },
  usage: {
    title: () => 'Rendimiento',
    data: () => { const s = shown(app); return [s?.id, !s?.pace] },
    draw() {
      const s = shown(app)
      board = s?.pace ? paceBoard() : null
      const now = board?.box ?? el('div', 'muted', s ? 'Esta conversación se abrió con una versión anterior de Steerbar. Ciérrala y vuelve a abrirla para ver su ritmo.' : 'Aún no hay ninguna conversación.')
      // El marcador se cuenta desde la transcripción, que solo se conoce la de los de casa
      return s && APPS[appOf(s)].own ? [now, scoreEntry()] : [now]
    },
  },
  shots: {
    title: () => 'Capturas: ' + (shown(app)?.images.length ?? 0),
    data: () => [shown(app)?.id, shown(app)?.images],
    draw() {
      const list = shown(app)?.images ?? []
      if (!list.length) return [el('div', 'muted', 'Todavía no hay ninguna.')]
      const grid = el('div', 'shots')
      for (const i of [...list].reverse()) {
        const img = el('img')
        img.alt = img.title = 'Captura de ' + new Date(i.at).toLocaleTimeString('es-ES')
        img.onclick = () => { for (const x of grid.children) x.classList.toggle('big', x === img && !img.classList.contains('big')) }
        urlOf(i.id).then(url => { img.src = url })
        grid.append(img)
      }
      return [grid]
    },
  },
  final: {
    title: () => (shown(app)?.status === 'idle' ? 'Respuesta completa' : 'En vivo'),
    data: () => { const s = shown(app); return [s?.id, s?.status, s?.status === 'idle' ? s.final?.text : s?.text] },
    draw() {
      const s = shown(app), text = s?.status === 'idle' ? s.final?.text || s.text : s?.text
      const body = el('div', text ? 'words' : 'muted', text ? null : 'Todavía no ha escrito nada.')
      if (text) body.append(rich(text))
      return [body]
    },
    follow: () => shown(app)?.status !== 'idle',      // en vivo sigue el final; una respuesta acabada se abre por el principio
  },
  result: {
    title: () => 'Listo · ' + APPS[appOfId(result.session)].name,
    data: () => {
      const s = sessions.get(result.session)
      return [result.queue, s.name, s.online, resultText(s)]
    },
    draw() {
      const s = sessions.get(result.session), text = resultText(s)
      const title = el('div', 'result-title', called(s))
      const body = el('div', 'words')
      if (text) body.append(rich(text))
      else body.textContent = 'Tarea completada.'
      const actions = el('div', 'result-actions')
      const copyText = button('Copiar', 'link', async () => {
        try {
          await navigator.clipboard.writeText(text)
          copyText.textContent = 'Copiado'
        } catch {
          getSelection().selectAllChildren(body)
          copyText.textContent = 'Ctrl + C'
        }
      })
      if (text) actions.append(copyText)
      if (shell && APPS[appOf(s)].own) actions.append(button('Abrir app', 'link', () => showAgent(appOf(s))))
      if (s.online && may(appOf(s), 'write')) actions.append(button('Responder', 'link', () => {
        if (result?.session !== s.id || s.turn?.id !== result.turn || state.some(st => st.notices.some(needsReply))) return
        // Al contestar, la siguiente respuesta espera a que acabes de escribir.
        replying = kept = opened = true
        go(appOf(s), keyOf(s))
        requestAnimationFrame(() => {
          if (!input.disabled && shown(app) === s) { window_('focus'); input.focus() }
          if (document.activeElement !== input) { replying = false; refresh() }
        })
      }))
      return [title, body, actions]
    },
  },
  step: {
    title: () => picked ? brief(picked.name, picked.input) : 'Detalle',
    data: () => picked ? [picked.id, picked.name, JSON.stringify(picked.input ?? {}), picked.end, picked.status] : [],
    draw() {
      if (!picked) return [el('div', 'muted', 'Todavía no hay ningún paso.')]
      return [commandBox({ tool: picked.name, input: picked.input ?? {} })]
    },
  },
  add: {
    title: () => 'Añadir',
    data: () => [APPS.map((one, a) => [one.name, one.can, ofApp(a).some(s => s.online)]), connected(), plugin, gpt, pluginError, offers.map(offer => offer.data())],
    draw() {
      const [claude, chat] = APPS.map((_, a) => ofApp(a).some(s => s.online)), ok = plugin === 'ok'
      return [
        ...connected().filter(a => may(a, 'new')).map(newEntry),
        ...offers.flatMap(offer => offer.draw()),
        item('Opciones', 'Capturas, movimiento, tamaño y reposo', false, () => openPanel('options')),
        el('h3', '', 'Conexiones'),
        entry(mark(ok && claude ? 'done' : ''), 'Claude', null, !ok ? (plugin === 'old' ? 'Hay que actualizar la conexión' : 'Sin conectar') : claude ? 'Conectado: sus sesiones aparecen solas' : 'Listo: abre una conversación nueva en Code'),
        button(ok ? 'Desconectar Claude' : plugin === 'old' ? 'Actualizar la conexión' : 'Conectar Claude', ok ? 'wide quiet' : 'wide', () => connect(!ok)),
        entry(mark(chat ? 'done' : ''), 'ChatGPT', null, chat ? 'Conectado: sus conversaciones aparecen solas' : gpt.hooks === 'none' ? 'No lo encuentro en este ordenador' : 'Listo: abre su ventana y escríbele algo'),
        ...(gpt.hooks === 'none' ? [] : chatgptChoices()),
        ...(pluginError ? [el('p', 'hint error', pluginError)] : []),
      ]
    },
  },
  // Para la página suelta: en la app, voz.js pone el suyo
  dictate: {
    title: () => 'Dictado',
    data: () => 0,
    draw: () => [el('div', '', 'Pulsa Windows + H con el cursor en el cuadro de texto.')],
  },
}

/* Las capturas se piden una vez y se sueltan cuando el núcleo ya no las guarda */
const pictures = new Map()
function urlOf(id) {
  if (!pictures.has(id)) pictures.set(id, download(id).catch(() => ''))
  return pictures.get(id)
}
function forget(id) {
  pictures.get(id)?.then(URL.revokeObjectURL)
  pictures.delete(id)
}

/* Lo que se puede elegir de ChatGPT. Ver sus conversaciones no depende de nada de esto. */
function chatgptChoices() {
  const { hooks, plan } = gpt, asks = hooks === 'ok' || hooks === 'review'
  const permits = {
    ok: 'Los permisos de Codex se contestan aquí o en ChatGPT, donde prefieras.',
    review: 'Para contestar aquí los permisos de Codex falta un clic tuyo: en ChatGPT, entra en Ajustes › Hooks y da por bueno el de Steerbar.',
    old: 'El aviso que tiene ChatGPT es de antes y no llega hasta aquí. Ponlo otra vez para contestar sus permisos desde la tarjeta.',
  }[hooks] ?? 'Los permisos de Codex se contestan en ChatGPT. Su chat normal no los pide.'
  return [
    el('div', 'muted', permits),
    button(!asks ? 'Contestar aquí sus permisos' : hooks === 'ok' ? 'Contestarlos solo en ChatGPT' : 'Mejor no: quitar el de Steerbar', asks ? 'wide quiet' : 'wide', () => connect(!asks, 'chatgpt')),
    el('div', 'muted', plan ? 'Cuando haga un plan, saldrá aquí. Vale para las conversaciones que empieces desde ahora.' : 'ChatGPT no apunta su plan si no se lo activas en sus ajustes.'),
    button(plan ? 'Dejar de apuntar su plan' : 'Activar su plan', 'wide quiet', () => connect(!plan, 'chatgpt-plan')),
  ]
}

async function connect(install, to = 'claude') {
  const r = await api('/ui/plugin', { install, app: to })
  if (r.ok) ({ plugin, chatgpt: gpt } = r)
  pluginError = r.ok ? '' : 'No se ha podido: ' + r.reason
  refresh()
}

/* Abrir el mismo panel otra vez lo cierra */
function openPanel(name) {
  contextMenu(false)
  if (panel === 'cropped' && name !== 'cropped') crop = null
  leaveResult()
  panel = panel === name ? '' : name
  if (panel) scroll.replaceChildren()
  panels[panel]?.open?.()
  if (panel === 'shots') dropNotices(app, n => n.type === 'image')
  if (panel === 'final') dropNotices(app, n => n.type === 'live' && n.session === shown(app)?.id)   // «Listo» solo se esconde mientras la lees entera
  drawn.panel = ''
  refresh()
}

function renderPanel() {
  // El resultado puede llegar de un proveedor distinto al que se está mirando.
  const owner = panel === 'approvals' ? state.findIndex(st => st.notices.includes(selectedRequest())) : -1
  if (panel) dress(detail, panel === 'result' ? appOfId(result.session) : owner >= 0 ? owner : app)
  Move.toggle(detail, !!panel, stage.classList.contains('arriba'))
  for (const name of ['agents', 'usage', 'shots', 'final']) $(name).classList.toggle('on', panel === name)
  if (!panel) return
  const p = panels[panel]
  $('heading').textContent = p.title()
  once('panel', [app, panel, p.data()], () => {
    const bottom = scroll.scrollTop + scroll.clientHeight >= scroll.scrollHeight - 20, was = scroll.scrollTop
    scroll.replaceChildren(...p.draw())
    scroll.scrollTop = p.follow?.() && bottom ? scroll.scrollHeight : was
  })
  if (panel === 'usage') board?.update(shown(app), limits(app))
}

/* El ritmo se mide siempre; el panel, solo cuando se ve */
setInterval(() => {
  const now = Date.now()
  for (const s of sessions.values()) measure(s, now)
  if (panel === 'usage') renderPanel()
}, TICK)
