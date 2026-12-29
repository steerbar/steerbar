'use strict'
/* Steerbar · qué hace ahora cada agente: la cara, la frase de estado y lo gastado */

const priority = ['idle', 'loading', 'working', 'thinking', 'done', 'error', 'question', 'permission']
function drawFace() {
  let mood = awaitingSnapshot ? 'loading' : 'idle'
  const sources = new Set()
  function offer(kind, a) {
    if (priority.indexOf(kind) < priority.indexOf(mood)) return
    if (mood !== kind) sources.clear()
    mood = kind
    sources.add(APPS[a].name)
  }
  state.forEach((st, a) => {
    if (buttonOf(a).hidden) return
    for (const n of st.notices) {
      if (needsReply(n)) offer(n.type, a)
      else if (n.type === 'done') { if (n.queue) offer(n.bad ? 'error' : 'done', a) }
      else if (n.bad) offer('error', a)
    }
  })
  for (const s of sessions.values()) {
    if (!s.online || s.stale || !attended(s)) continue
    const a = appOf(s)
    if (s.status === 'waiting' && !asking(s)) offer(s.waitingFor === 'input needed' ? 'question' : 'permission', a)
    if (s.status === 'busy') offer(s.pace?.phase === 'think' ? 'thinking' : 'working', a)
  }
  const face = $('face')
  if (face.dataset.mood !== mood) face.dataset.mood = mood
  FaceMotion.show(mood)
  face.classList.toggle('waiting', mood === 'permission' || mood === 'question')
  const label = 'Steerbar · ' + tr('status.' + mood) + (sources.size ? ' · ' + [...sources].join(', ') : '')
  if (face.ariaLabel !== label) face.ariaLabel = label
  face.title = label + '\n' + tr(kept ? 'hint.collapse' : 'hint.expand')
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
