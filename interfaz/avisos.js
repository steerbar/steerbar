'use strict'
/* Steerbar · los avisos
   Permisos, preguntas, respuestas terminadas y capturas: cuándo salen, cuánto duran y qué se contesta. */

/* ---------- Avisos ---------- */

const needsReply = n => !!n && 'rank' in types[n.type]
/* Lo escrito en el chat, ¿contesta a este aviso? */
const takesText = n => !!n?.canReply && !n.sending

/* El que espera respuesta y va primero, sin contar los que has dejado para luego al irte a otra
   pestaña. Si estás escribiendo la de uno, ese no se cambia bajo tus dedos. */
function topNotice(a) {
  const list = state[a].notices.filter(n => needsReply(n) && !n.later && !n.separate)
  return list.find(n => n.id === state[a].draftFor) ?? list.reduce((x, n) => (!x || types[n.type].rank > types[x.type].rank ? n : x), undefined)
}

function dropNotices(a, test) { state[a].notices = state[a].notices.filter(n => !test(n)) }

/* Despliega un aviso durante un rato. Uno del mismo tipo y sesión sigue con el que ya había.
   Sin tiempo, se queda hasta que se le ponga uno. */
function pop(a, notice, ms = types[notice.type].ttl) {
  const old = state[a].notices.find(n => n.type === notice.type && n.session === notice.session)
  const n = Object.assign(old ?? {}, notice)
  if (!old) state[a].notices.push(n)
  foldAfter(n, ms)
  return n
}

function foldAfter(n, ms) {
  clearTimeout(n.timer)
  if (!ms) return
  n.timer = setTimeout(() => {
    const a = state.findIndex(st => st.notices.includes(n))
    if (a < 0) return
    if (opened && n.status !== 'delivered') return foldAfter(n, 2000)   // con el ratón encima lo estás leyendo
    if (n.type === 'live' && beingRead(sessions.get(n.session))) return foldAfter(n, 1000)   // y si suena, escuchándolo
    if (topNotice(a)) return foldAfter(n, 6000)                         // lo tapa uno que espera respuesta
    dropNotices(a, x => x === n)
    refresh()
  }, ms)
}

function ack(a, text, bad = false) {
  pop(a, { type: 'ack', message: '', status: '', text, from: null, bad }, bad ? 9000 : types.ack.ttl)
  refresh()
}

/* Una sesión de Code que ya estaba abierta al conectar Claude se lee de su ventana: sale lo que hace y su
   plan, pero sus permisos no pasan por aquí. Hay que decirlo, y una vez basta. Se espera un poco porque
   la que acaba de empezar también se ve así hasta que llega por el plugin. */
const LINKING = 20000, explained = new Set()
const isUnlinked = s => (plugin === 'ok' || !!s?.terminal) && !!s?.local && s.online && s.status === 'busy' && Date.now() - s.turn.at >= LINKING
/* De una terminal se sabe seguro: antes de enseñarla ya se le ha dado tiempo al plugin */
const isApart = s => isUnlinked(s) || (!!s?.terminal && !!s.local && s.online)
const whyUnlinked = s => tr(s.blocked ? s.terminal ? 'notice.blocked' : 'notice.blockedApp' : !s.terminal ? 'notice.unlinked' : plugin === 'ok' ? 'notice.unlinkedTerminal' : 'notice.unconnected')
function explainUnlinked(a, s) {
  if (!isUnlinked(s) || explained.has(called(s)) || !kept || state[a].notices.some(n => n.type === 'ack')) return
  explained.add(called(s))
  const text = () => whyUnlinked(s)
  pop(a, { type: 'ack', session: s.id, message: '', status: '', text, from: null, bad: false }, reading(text()))
  refresh()
}

/* Al ir a ChatGPT, los permisos que esperaban aquí te los pide él; al volver, ya los has visto */
document.addEventListener('front', e => {
  const was = front
  front = e.detail
  state.forEach((st, a) => {
    if (APPS[a].id === front) st.notices.filter(n => n.request?.app).forEach(leave)
    else if (APPS[a].id === was) dropNotices(a, n => n.left)
  })
  refresh()
})

function finished(a, s) {
  dropNotices(a, n => n.type === 'live' && n.session === s.id)
  if (s.turn.reason === 'aborted' || s.auto) return
  const bad = s.turn.reason !== 'answer'
  const n = pop(a, { type: 'done', session: s.id, turn: s.turn.id, bad, refused: s.turn.reason === 'refusal', text: s.final?.text ?? '', far: false })
  n.queue = ++resultNumber
  if (a === app && !opened && front !== APPS[a].id) glow = { id: s.turn.id, session: s.id, color: bad ? WRONG : types.done.accent }
  if (a !== app || s !== shown(a)) unseen.add(s.id)
}

/* What finishes gets its own island. The card only keeps the failure that was already there when Steerbar
   opened. */
const showsDone = (n, s) => n.far && n.bad && n.session === s?.id && panel !== 'final'

/* La cola vive en los avisos de cada turno. Al reconectar no se vuelve a anunciar el historial.
   Presentar una respuesta nunca cambia la pestaña, el proveedor ni el destino del borrador. */
let resultNumber = 0, result = null, resultAt = 0
const resultText = s => s?.final?.text || (s?.textTurn === s?.turn?.id ? s?.text : '') || ''

/* What is said when it finishes without writing anything: how it went, with what is known */
function silence(s) {
  const { at, end, reason } = s.turn, done = s.tasks.filter(t => t.status === 'completed').length
  return [
    tr({ answer: 'answer.silent', refusal: 'answer.silentRefusal' }[reason] ?? 'answer.silentError'),
    at > 0 && end - at >= 1000 && tr('answer.took', { time: clock(end - at) }),
    s.tasks.length > 0 && !s.more && tr('answer.plan', { done, total: s.tasks.length }),
  ].filter(Boolean).join(' ')
}

/* The ones waiting for you to see them, in order of arrival */
const results = () => state.flatMap(st => st.notices).filter(n => {
  const s = n.queue && sessions.get(n.session)
  return s && s.turn?.id === n.turn && s.status === 'idle'
}).sort((x, y) => x.queue - y.queue)

/* With `defer` it comes back later. Otherwise, you have already seen it. */
function leaveResult(defer = false) {
  if (!result) return
  if (!defer) {
    result.queue = 0
    unseen.delete(result.session)
    if (glow?.session === result.session && glow.id === result.turn) glow = null
  }
  result = null
  panel = ''
  drawn.panel = ''
}

/* It stays until you close it, reply or something needs your answer. The rest queue behind it, and you can move
   on to the next one without closing this one. */
function nextResult() {
  const last = result
  hush(answerId(last.session, last.turn))
  leaveResult(true)
  last.queue = ++resultNumber
  refresh()
}
function dropResults() {
  for (const n of results()) n.queue = 0
  leaveResult()
}

function presentResult() {
  const next = results()[0], blocked = state.some(st => st.notices.some(needsReply))
  if (result && (blocked || result !== next)) leaveResult(blocked)
  if (!next || blocked || panel || offline || talk.on || talk.ending || input.value || here() === NEW) return
  result = next
  panel = 'result'
  drawn.panel = ''
  resultAt = performance.now()
  scroll.scrollTop = 0
  greet(next)
}

/* The input writes to the conversation on screen, and the result may belong to another one: then its title
   takes you there, with the result still in front. When collapsed there is no input, so it does too. */
const resultAway = () => !kept || sessions.get(result.session) !== shown(app)
function visitResult() {
  const s = sessions.get(result.session)
  kept = opened = true
  go(appOf(s), keyOf(s))
}

/* Al reabrir Steerbar, la respuesta con la que acabó cada conversación vuelve a estar */
function restoreFinals(list = sessions.values()) {
  for (const s of list) {
    const a = appOf(s), t = s.turn
    if (s.auto || s.status !== 'idle' || !t?.end || t.reason === 'aborted' || !s.final?.text || hiddenFinals.has(t.id)) continue
    if (state[a].notices.some(n => n.type === 'done' && n.session === s.id)) continue
    pop(a, { type: 'done', session: s.id, turn: t.id, bad: t.reason !== 'answer', refused: t.reason === 'refusal', text: s.final.text, far: true })
  }
}

/* Se despliegan cuando ya se pueden enseñar, para que la tarjeta crezca una sola vez */
async function newImages(a, s, list) {
  const ready = await Promise.all(list.map(async ({ id }) => {
    const img = new Image()
    img.src = await urlOf(id)
    await img.decode().catch(() => {})
    return { id, img }
  }))
  const shots = ready.filter(x => x.img.naturalWidth && sessions.get(s.id) === s && s.images.some(i => i.id === x.id))
  if (!shots.length) return
  const old = state[a].notices.find(n => n.type === 'image' && n.session === s.id)
  pop(a, { type: 'image', session: s.id, shots: [...(old?.shots ?? []), ...shots].slice(-4) })
  refresh()
}

/* Vuelve a mirar una sesión dentro de un momento, si sigue ahí */
const lookAgain = (s, look, ms) => setTimeout(() => { if (sessions.get(s.id) === s) { look(s); refresh() } }, ms)

/* Claude espera algo que el plugin no puede contestar desde aquí: se avisa igual */
function watchWaiting(s) {
  const id = 'wait-' + s.id, a = appOf(s)
  if (s.status !== 'waiting' || !s.online) {
    s.waitingAt = 0
    return dropNotices(a, n => n.id === id)
  }
  if (!s.waitingAt) { s.waitingAt = Date.now(); lookAgain(s, watchWaiting, WAIT_GRACE + 50) }
  const known = state[a].notices.some(n => needsReply(n) && n.session === s.id)
  if (known || Date.now() - s.waitingAt < WAIT_GRACE) return
  const question = s.waitingFor === 'input needed'
  state[a].notices.push({ id, type: question ? 'question' : 'permission', session: s.id, get text() { return question ? tr('notice.waitAnswer') : tr('notice.waitPermission') } })
  wake(a)
}

/* Claude ha abierto una ventana suya para pedirte algo */
function watchDialogs(s) {
  const a = appOf(s), open = s.online ? s.tools.filter(t => !t.end && dialogOf(t)) : []
  dropNotices(a, n => n.session === s.id && n.tool && !open.some(t => t.id === n.tool))
  for (const t of open) {
    if (state[a].notices.some(n => n.tool === t.id)) continue
    // Si ya tenía permiso no abre nada y acaba enseguida
    if (Date.now() - t.at < WAIT_GRACE) { lookAgain(s, watchDialogs, WAIT_GRACE); continue }
    state[a].notices.push({ id: 'dialog-' + t.id, type: 'permission', session: s.id, tool: t.id, get text() { return dialogOf(t) } })
    wake(a)
  }
}

/* ChatGPT puede dejarte una pregunta hecha y seguir trabajando. Se le contesta con un mensaje. */
function watchQuestions(s) {
  const open = s.online ? s.questions ?? [] : []
  dropNotices(appOf(s), n => n.session === s.id && n.request?.loose && !open.some(q => q.id === n.id))
  for (const q of open) if (!settled.has(q.id)) openRequest({ id: q.id, session: s.id, kind: 'question', loose: true, input: { questions: q.questions } })
}

/* La respuesta sola, o cada una con su pregunta si hay varias */
function settle(n, answers) {
  const list = Object.entries(answers)
  settled.add(n.id)
  dropNotices(appOfId(n.session), x => x === n)
  if (list.length) message(n.session, list.length > 1 ? list.map(([q, a]) => q + '\n' + a).join('\n\n') : list[0][1])
  refresh()
}

const isAsking = list => Array.isArray(list) && list.length > 0 && list.every(q => typeof q?.question === 'string' && (q.options == null || Array.isArray(q.options)))

function openRequest(r) {
  // Sin algo que enseñar no se puede contestar aquí
  const known = r?.input && typeof r.input === 'object' && !Array.isArray(r.input)
  if (!known || (r.kind === 'question' && !isAsking(r.input.questions))) return
  const a = r.app ? appOf(r) : appOfId(r.session), st = state[a]
  if (st.notices.some(n => n.id === r.id)) return
  // El hook de un hijo puede llegar antes de su sesión. El permiso sigue
  // ligado a la petición real, sin convertir al hijo en un chat seleccionable.
  const separate = !r.loose && (!!r.agent || (r.app === 'chatgpt' && !sessions.has(r.session)))
  // Lo que se estaba enseñando deja sitio y ya no vuelve: ahora toca contestar
  dropNotices(a, n => n.id === 'wait-' + r.session || (!separate && (n.type === 'live' || n.type === 'image')))
  const n = { id: r.id, type: r.kind === 'question' ? 'question' : 'permission', session: r.session, canReply: true, request: r, step: 0, answers: {}, picks: [], failed: 0, separate }
  st.notices.push(n)
  if (r.app && r.app === front) leave(n)      // ya lo tienes delante: que te lo pida él
  else wake(separate ? app : a)
}

/* El primer permiso de una conversación nueva de ChatGPT llega antes que ella, y se aparta por si es de
   un subagente. Si luego resulta ser una de las que se ven, pasa a la suya. Lo que ya se está
   contestando se queda donde está. */
function reclaim(s) {
  const a = appOf(s), busy = panel === 'approvals' ? selectedRequest() : null
  const mine = state[a].notices.filter(n => n.separate && !n.request.agent && n.session === s.id && !n.sending && n !== busy)
  if (!mine.length) return
  for (const n of mine) n.separate = false
  dropNotices(a, n => n.type === 'live' || n.type === 'image')
  wake(a)
}

/* El permiso se contesta en la propia aplicación. Se recuerda hasta que siga trabajando. */
function leave(n) {
  if (n.sending) return
  n.sending = true
  api('/ui/answer', { request: n.id, answer: { action: 'app' } })
  const a = state.findIndex(st => st.notices.includes(n))
  dropNotices(a, x => x === n)
  if (!n.separate) state[a].notices.push({ id: 'app-' + n.id, type: 'permission', session: n.session, left: Date.now(), get text() { return tr('notice.there') } })
  refresh()
}
function watchLeft(s) {
  dropNotices(appOf(s), n => n.session === s.id && n.left && (s.status !== 'busy' || !s.online || s.tools.some(t => t.end > n.left || t.at > n.left)))
}

function closeRequest(m) {
  const { request, by } = m
  state.forEach((st, a) => {
    const n = st.notices.find(x => x.id === request)
    if (!n) return
    // Que dé tiempo a ver qué has contestado
    const left = by === 'steerbar' && n.pressed ? n.pressed + SETTLE - performance.now() : 0
    if (left > 0) return void setTimeout(() => { closeRequest(m); refresh() }, left)
    if (n.approved && n === topNotice(app)) landing = { id: request, from: msg.querySelector('.cmd')?.getBoundingClientRect() }
    dropNotices(a, x => x === n)
    const writing = st.draftFor === request && st.draft
    if (st.draftFor === request) { st.draftFor = ''; st.draftSession = n.session }
    if (by === 'steerbar' && !n.pressed) ack(a, tr('notice.sent'))
    else if (by === 'failed') ack(a, tr('notice.late', { app: APPS[a].name }), true)
    else if (by === 'app') ack(a, tr('notice.answered', { app: APPS[a].name }) + (writing ? tr('notice.draft') : ''))
  })
}

/* Manda la respuesta. El aviso sigue en su sitio hasta que el núcleo confirme. */
async function reply(n, answer) {
  if (n.sending || !state.some(st => st.notices.includes(n))) return
  n.sending = true
  // El error de antes se tapa sin redibujar el aviso, que borraría lo que acabas de pulsar
  if (n.failed && n === topNotice(app)) msg.querySelector('.error')?.style.setProperty('visibility', 'hidden')
  refresh()
  const r = await api('/ui/answer', { request: n.id, answer })
  if (!r.ok) {
    const owner = state.findIndex(st => st.notices.includes(n))
    if (owner < 0) return
    Object.assign(n, { sending: false, pressed: 0, approved: false, failed: n.failed + 1, error: tr('notice.check', { reason: r.reason, app: APPS[owner].name }) })
    refresh()
  }
}

/* La respuesta se ve en los propios botones: el color nace donde pulsas y se los come */
function decide(n, action, e, text) {
  if (n.sending) return
  const plan = n.request.kind === 'plan', yes = action !== 'deny'
  n.pressed = performance.now()
  n.approved = yes && !plan
  const buttons = n === topNotice(app) && msg.querySelector('.acts')
  if (buttons) Move.fill(buttons, e, yes ? 'yes' : 'no', plan ? (yes ? tr('notice.approved') : tr('notice.planning')) : tr('confirmed.' + action))
  reply(n, text ? { action, text } : { action })
}

function answerStep(n, text) {
  const list = n.request.input.questions
  n.answers[list[n.step].question] = text
  if (n.step + 1 < list.length) { n.step++; return refresh() }
  if (n.request.loose) return settle(n, n.answers)
  n.pressed = performance.now() - SETTLE + 250
  reply(n, { action: 'answer', answers: n.answers })
}
