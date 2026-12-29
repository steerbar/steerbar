'use strict'
/* Steerbar · qué hace ahora cada agente: la cara, la frase de estado y lo gastado */

const priority = ['idle', 'loading', 'working', 'thinking', 'done', 'error', 'question', 'permission']
let faceTimer
function drawFace() {
  clearTimeout(faceTimer)
  let mood = awaitingSnapshot ? 'loading' : 'idle', act = {}
  const sources = new Set(), about = new Set()
  /* `id` es de quién es: si llega otro, la cara vuelve a hacer su gesto */
  function offer(kind, a, id, what = {}) {
    if (priority.indexOf(kind) < priority.indexOf(mood)) return
    if (mood !== kind) for (const list of [sources, about]) list.clear()
    mood = kind
    act = what
    sources.add(APPS[a].name)
    if (id) about.add(id)
  }
  state.forEach((st, a) => {
    if (buttonOf(a).hidden) return
    for (const n of st.notices) {
      if (needsReply(n)) offer(n.type, a, n.session, SIGNS[n.type])
      else if (n.type === 'done') { if (n.queue) offer(n.bad ? 'error' : 'done', a, n.session + ' ' + n.turn, endOf(a, n)) }
      else if (n.bad) offer('error', a, n.text, SIGNS.error)
    }
  })
  const live = [...sessions.values()].filter(s => s.online && !s.stale && attended(s))
  for (const s of live) if (s.status === 'waiting' && !asking(s)) {
    const kind = s.waitingFor === 'input needed' ? 'question' : 'permission'
    offer(kind, appOf(s), s.id, SIGNS[kind])
  }
  // Con varias a la vez, la cara hace lo de la conversación que se ve o, si esa no trabaja, lo de la última que ha empezado
  const busy = live.filter(s => s.status === 'busy'), seen = shown(app)
  const lead = busy.includes(seen) ? seen : busy.reduce((x, y) => (y.turn?.at ?? 0) > (x?.turn?.at ?? 0) ? y : x, busy[0])
  const moodOf = s => s.pace?.phase === 'think' ? 'thinking' : 'working'
  for (const s of busy) if (moodOf(s) === moodOf(lead)) offer(moodOf(lead), appOf(s), '', actOf(lead))
  // Te escucha mientras dictas, salvo que algo te espere
  if (talk.on && mood !== 'permission' && mood !== 'question') act = { face: 'listening' }
  const face = $('face')
  if (face.dataset.mood !== mood) face.dataset.mood = mood
  FaceMotion.show(act.face ?? mood, { ...act, about: [...about] })
  if (act.until) faceTimer = setTimeout(() => drawFace(), act.until - Date.now())
  face.classList.toggle('waiting', mood === 'permission' || mood === 'question')
  const label = 'Steerbar · ' + tr('status.' + mood) + (sources.size ? ' · ' + [...sources].join(', ') : '')
  if (face.ariaLabel !== label) face.ariaLabel = label
  face.title = label + '\n' + tr(kept ? 'hint.collapse' : 'hint.expand')
}

/* Lo que se dibuja cuando algo te espera o ha fallado */
const SIGNS = { permission: { drawing: 'lock' }, question: {}, error: { drawing: 'cross' } }

/* Qué cara pone al acabar un turno: con el plan entero, media sonrisa; si se ha acabado el uso, a dormir. Si llevaba
   mucho, antes se sorprende. */
const LONG_TURN = 30 * 60000
function endOf(a, n) {
  const s = sessions.get(n.session)
  if (n.bad) return limits(a).some(l => !l.old && l.percentUsed >= 100) ? { face: 'asleep', drawing: 'clock' } : SIGNS.error
  const { at = 0, end = 0 } = s?.turn ?? {}, tasks = s?.tasks ?? []
  return {
    face: tasks.length && tasks.every(t => t.status === 'completed') ? 'plan' : 'done', drawing: 'check',
    first: at > 0 && end - at >= LONG_TURN ? 'surprise' : '',
  }
}

/* Qué hace mientras trabaja: la cara y el dibujo que se turna con ella. Casi todas las herramientas acaban en un
   suspiro, así que la última cuenta un poco más: si no, no daría tiempo a verla. */
const RECENT = 3000
function actOf(s) {
  const now = Date.now(), tools = s.tools.filter(t => !t.agent && !HIDDEN.test(t.name))
  // Claude avisa mientras resume la conversación; ChatGPT, cuando ya lo ha hecho
  if (s.folding || now - (s.folded ?? 0) < RECENT) return { face: 'working', drawing: 'fold', until: s.folding ? 0 : s.folded + RECENT }
  const going = tools.findLast(t => !t.end), last = going ?? tools.at(-1), left = going ? Infinity : last ? last.end + RECENT - now : 0
  // Un final que todavía no ha llegado es de un reloj que va mal
  if (going || left > 0 && left <= RECENT + 1000) return { face: 'working', drawing: artOf(last), until: going ? 0 : last.end + RECENT }
  if (s.turn?.end && s.agents.some(x => !x.end && !x.review)) return { face: 'working', drawing: 'team' }
  if (s.pace?.phase === 'think') return { face: 'thinking', drawing: 'think' }
  return { face: 'working', drawing: s.pace?.phase === 'write' ? 'write' : '' }
}

/* El título que le ha puesto Claude. Mientras no lo tenga, tu primer mensaje: el proyecto es el mismo
   en todas las terminales abiertas en él, y con él no se distinguen. */
const scratch = s => /^scratch-\d{4}-/.test(s.project)
const called = s => preferences.aliases.get(sessionRef(s)) || originalName(s)

/* Las que lanza un programa (`claude -p`) no son una ventana tuya: no tienen pestaña ni avisan. Siguen
   en la lista, y salen si te piden algo. */
const attended = s => !s.auto || awaits(s)

/* El permiso o la pregunta que la tiene parada */
const asking = s => state[appOf(s)].notices.find(n => needsReply(n) && n.session === s.id && !n.request?.loose && !n.separate)

/* Qué hace ahora: la frase, el color del punto y si lleva brillo. Todas las frases están aquí. */
function statusOf(s) {
  if (offline) return [tr('status.offline'), 'off']
  if (!s) return [tr('status.noSession'), 'off']
  if (!s.online) return [tr('status.closed'), 'off']
  // `stale`: la base falló en esta vuelta y se republica el último estado válido.
  // No es un estado nuevo: se dice que se está cargando, no que trabaja ni que está en reposo.
  if (s.stale) return [tr('status.refresh'), 'off']
  const n = asking(s)
  if (s.status === 'waiting' || (n && s.status === 'busy')) {
    const ask = s.waitingFor === 'input needed' || n?.type === 'question'
    if (n && !n.canReply) return [tr('status.elsewhere', { app: APPS[appOf(s)].name }), ask ? 'ask' : 'wait']
    if (n?.request?.kind === 'plan') return [tr('status.plan'), 'wait']
    return ask ? [tr('status.asks'), 'ask'] : [tr('status.needsPermission'), 'wait']
  }
  if (s.status === 'busy') {
    const tool = s.tools.findLast(t => !t.end && !t.agent && !HIDDEN.test(t.name))
    if (tool) return [doing(tool.name, tool.input), 'go']
    if (s.pace?.phase === 'think') return [tr('status.thinking'), 'talk', true]
    if (s.pace?.phase === 'write') return [tr('status.writing'), 'talk', true]
    return [s.turn?.end && s.agents.some(x => !x.end && !x.review) ? tr('status.waiting') : tr('status.working'), 'go']
  }
  if (!s.turn?.end) return [tr('status.idle'), 'off']
  return { answer: [tr('status.done'), 'done'], aborted: [tr('status.stopped'), 'off'] }[s.turn.reason] ?? [tr('status.failed'), 'bad']
}

/* Los límites son de la cuenta: de cada uno vale el dato más nuevo, lo diga una sesión o la ventana
   de la aplicación. El de un plazo que ya ha terminado no dice nada del de ahora. Y si después ha
   trabajado otra conversación, se ha quedado viejo: así pasa con las que corren en la nube. */
const USAGE_TTL = 600000
function limits(a) {
  const all = ofApp(a), now = Date.now(), at = s => s.limitsAt ?? 0, best = new Map()
  // Lo que se habla en el chat normal de ChatGPT no cuenta para los límites de Codex; lo de Codex en la nube, sí
  const worked = Math.max(0, ...all.filter(s => s.app !== 'chatgpt' || s.cloud || !s.id.startsWith('ventana-')).map(s => (s.turn ? s.turn.end || now : 0)))
  for (const s of [...all, usage[APPS[a].id]].filter(s => s?.limits?.length).sort((x, y) => at(y) - at(x))) for (const l of s.limits) {
    if (l.resetsAt ? new Date(l.resetsAt) < now : now - at(s) > USAGE_TTL) continue
    const known = best.get(l.kind)
    if (known) known.resetsAt ??= l.resetsAt
    else best.set(l.kind, { ...l, old: at(s) < worked - USAGE_TTL })
  }
  return [...best.values()]
}

/* El que está siempre a la vista: el de 5 horas, menos cuando el de la semana es el que te va a parar */
function pressing(a) {
  const of = kind => limits(a).find(l => l.kind === kind && !l.old), five = of('five_hour'), week = of('seven_day')
  return week && (!five || week.percentUsed >= Math.max(80, five.percentUsed)) ? week : five
}
