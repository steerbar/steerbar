'use strict'
/* Steerbar · qué hace ahora cada agente: la cara, la frase de estado y lo gastado */

const moods = {
  idle: 'En reposo', loading: 'Empezando', working: 'Trabajando', thinking: 'Pensando',
  done: 'Terminado', error: 'Error', question: 'Pregunta pendiente', permission: 'Permiso pendiente',
}
const priority = Object.keys(moods)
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
      else if (n.type === 'done' && n.queue) offer('done', a)
      else if (n.bad && !n.far) offer('error', a)
    }
  })
  for (const s of sessions.values()) {
    if (!s.online || s.stale) continue
    const a = appOf(s)
    if (s.status === 'waiting' && !asking(s)) offer(s.waitingFor === 'input needed' ? 'question' : 'permission', a)
    if (s.status === 'busy') offer(s.pace?.phase === 'think' ? 'thinking' : 'working', a)
  }
  const face = $('face')
  if (face.dataset.mood !== mood) face.dataset.mood = mood
  FaceMotion.show(resting && mood === 'idle' ? 'ready' : mood)
  face.classList.toggle('waiting', mood === 'permission' || mood === 'question')
  const label = 'Steerbar · ' + moods[mood] + (sources.size ? ' · ' + [...sources].join(', ') : '')
  if (face.title !== label) face.title = face.ariaLabel = label
}

/* El título que le ha puesto Claude. Mientras no lo tenga, el proyecto; y sin proyecto, tu
   primer mensaje. */
const scratch = s => /^scratch-\d{4}-/.test(s.project)
const called = s => preferences.aliases.get(sessionRef(s)) || originalName(s)

/* El permiso o la pregunta que la tiene parada */
const asking = s => state[appOf(s)].notices.find(n => needsReply(n) && n.session === s.id && !n.request?.loose && !n.separate)

/* Qué hace ahora: la frase, el color del punto y si lleva brillo. Todas las frases están aquí. */
function statusOf(s) {
  if (offline) return ['Sin conexión', 'off']
  if (!s) return ['Sin sesión', 'off']
  if (!s.online) return ['Conversación cerrada', 'off']
  // `stale`: la base falló en esta vuelta y se republica el último estado válido.
  // No es un estado nuevo: se dice que se está cargando, no que trabaja ni que está en reposo.
  if (s.stale) return ['Cargando…', 'off']
  const n = asking(s)
  if (s.status === 'waiting' || (n && s.status === 'busy')) {
    const ask = s.waitingFor === 'input needed' || n?.type === 'question'
    if (n && !n.canReply) return ['Te espera en ' + APPS[appOf(s)].name, ask ? 'ask' : 'wait']
    if (n?.request?.kind === 'plan') return ['Te propone un plan', 'wait']
    return ask ? ['Te hace una pregunta', 'ask'] : ['Necesita tu permiso', 'wait']
  }
  if (s.status === 'busy') {
    const tool = s.tools.findLast(t => !t.end && !t.agent && !HIDDEN.test(t.name))
    if (tool) return [doing(tool.name, tool.input), 'go']
    if (s.pace?.phase === 'think') return ['Pensando', 'talk', true]
    if (s.pace?.phase === 'write') return ['Escribiendo', 'talk', true]
    return [s.turn?.end && s.agents.some(x => !x.end && !x.review) ? 'Espera a sus subagentes' : 'Trabajando', 'go']
  }
  if (!s.turn?.end) return ['En reposo', 'off']
  return { answer: ['Terminado', 'done'], aborted: ['Parado', 'off'] }[s.turn.reason] ?? ['Se ha parado por un error', 'bad']
}

/* Los límites son de la cuenta: de cada uno vale el dato más nuevo, lo diga una sesión o la ventana
   de la aplicación. El de un plazo que ya ha terminado no dice nada del de ahora. Y si después ha
   trabajado otra conversación, se ha quedado viejo: así pasa con las que corren en la nube. */
const USAGE_TTL = 600000
function limits(a) {
  const all = ofApp(a), now = Date.now(), at = s => s.limitsAt ?? 0, best = new Map()
  // Lo que se habla en el chat normal de ChatGPT no cuenta para los límites de Codex
  const worked = Math.max(0, ...all.filter(s => s.app !== 'chatgpt' || !s.id.startsWith('ventana-')).map(s => (s.turn ? s.turn.end || now : 0)))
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
