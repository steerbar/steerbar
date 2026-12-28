'use strict'
/* Steerbar · la partida
   El marcador de toda la conversación. Lo cuenta el núcleo desde la transcripción, así que vale
   también para lo que pasó antes de abrir Steerbar. */

const KINDS = [
  ['Comandos', /^(Bash|PowerShell)/],
  ['Cambiar archivos', /^(Write|Edit|NotebookEdit)$/],
  ['Leer y buscar', /^(Read|Grep|Glob)$/],
  ['Pantalla', /^mcp__computer-use__/],
  ['Internet', /^Web|^mcp__.*(chrome|browser)/i],
  ['Subagentes', /^(Agent|Task)$/],
  ['Otras', /(?:)/],
]
const short = new Intl.NumberFormat('es-ES', { notation: 'compact', maximumSignificantDigits: 3 })
const count = (n, one, many) => `${number.format(n)} ${n === 1 ? one : many}`

function span(ms) {
  const m = Math.round(ms / 60000)
  return ms < 60000 ? Math.round(ms / 1000) + ' s' : m < 60 ? m + ' min' : `${Math.floor(m / 60)} h ${m % 60} min`
}

function scoreBoard(x) {
  const kinds = KINDS.map(([name]) => ({ name, n: 0 }))
  for (const tool in x.tools) if (!HIDDEN.test(tool)) kinds[KINDS.findIndex(k => k[1].test(tool))].n += x.tools[tool]
  const actions = sum(kinds, k => k.n), most = Math.max(...kinds.map(k => k.n))

  const stats = el('div', 'stats')
  for (const [value, name] of [[span(x.working), 'trabajando'], [number.format(actions), actions === 1 ? 'acción' : 'acciones'], [short.format(x.tokens), 'tokens']]) {
    const e = el('div')
    e.append(el('b', '', value), el('span', 'muted', name))
    stats.append(e)
  }

  const facts = el('div', 'facts-list')
  for (const [name, value] of [
    ['Mejor racha', x.streak && count(x.streak, 'acción sin fallar', 'acciones sin fallar')],
    ['Fallos', x.failed && number.format(x.failed)],
    ['Turno más largo', span(x.longest)],
    ['Mensajes tuyos', x.turns && number.format(x.turns)],
    ['Archivos', x.files && `${count(x.files, 'archivo', 'archivos')} · +${number.format(x.added)} −${number.format(x.removed)} líneas`],
    ['Permisos', (x.allowed || x.denied) && [x.allowed && count(x.allowed, 'dado', 'dados'), x.denied && count(x.denied, 'denegado', 'denegados')].filter(Boolean).join(' · ')],
    ['Subagentes', x.agents.count && `${number.format(x.agents.count)} · ${count(x.agents.actions, 'acción', 'acciones')} · ${short.format(x.agents.tokens)} tokens`],
  ]) {
    if (!value) continue
    const row = el('div', 'row')
    row.append(el('span', 'muted', name), el('span', '', value))
    facts.append(row)
  }

  const bars = el('div', 'meters')
  for (const k of kinds.filter(k => k.n).sort((a, b) => b.n - a.n)) {
    const e = el('div', 'meter'), head = el('div', 'row'), track = el('div', 'track'), fill = el('i')
    head.append(k.name, el('span', '', number.format(k.n)))
    fill.style.width = k.n / most * 100 + '%'
    track.append(fill)
    e.append(head, track)
    bars.append(e)
  }
  return [stats, facts, bars]
}

/* Mientras se mira, se vuelve a contar cada poco */
let score = null
async function loadScore() {
  const id = shown(app)?.id
  if (panel !== 'score' || !id) return
  const r = await api('/ui/score', { session: id })
  score = r.tools ? { id, ...r } : null
  refresh()
}
setInterval(loadScore, 3000)

panels.score = {
  title: () => 'Partida',
  open: () => loadScore(),
  data: () => [shown(app)?.id, score],
  draw: () => (score && score.id === shown(app)?.id ? scoreBoard(score) : [el('div', 'muted', 'Contando…')]),
}

/* Lo que lleva al marcador desde el panel de rendimiento */
const scoreEntry = () => item('Partida', 'Toda la conversación en números', false, () => openPanel('score'))
