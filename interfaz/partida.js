'use strict'
/* Steerbar · la partida
   El marcador de toda la conversación. Lo cuenta el núcleo desde la transcripción, así que vale
   también para lo que pasó antes de abrir Steerbar. */

function span(ms) {
  const m = Math.round(ms / 60000)
  return ms < 60000 ? tr('time.seconds', { seconds: Math.round(ms / 1000) }) : m < 60 ? tr('time.minutes', { minutes: m }) : tr('time.duration', { hours: Math.floor(m / 60), minutes: m % 60 })
}

// Below one cent it shows more decimals, so it doesn't look like it was free
const dollars = usd => new Intl.NumberFormat(locale, { style: 'currency', currency: 'USD', useGrouping: 'always', ...(usd < .01 && { maximumSignificantDigits: 1 }) }).format(usd)

function scoreBoard(x) {
  const KINDS = [
    [tr('score.commands'), /^(Bash|PowerShell)/],
    [tr('score.change'), /^(Write|Edit|NotebookEdit)$/],
    [tr('score.read'), /^(Read|Grep|Glob)$/],
    [tr('score.screen'), /^mcp__computer-use__/],
    [tr('score.internet'), /^Web|^mcp__.*(chrome|browser)/i],
    [tr('nav.agents'), /^(Agent|Task)$/],
    [tr('score.other'), /(?:)/],
  ]
  const kinds = KINDS.map(([name]) => ({ name, n: 0 }))
  for (const tool in x.tools) if (!HIDDEN.test(tool)) kinds[KINDS.findIndex(k => k[1].test(tool))].n += x.tools[tool]
  const actions = sum(kinds, k => k.n), most = Math.max(...kinds.map(k => k.n))

  const stats = el('div', 'stats')
  for (const [value, name] of [[span(x.working), tr('score.working')], [number.format(actions), tr('score.action', { count: actions })], [short.format(x.tokens), tr('score.tokens')]]) {
    const e = el('div')
    e.append(el('b', '', value), el('span', 'muted', name))
    stats.append(e)
  }

  const facts = el('div', 'facts-list')
  for (const [name, value] of [
    [tr('score.streak'), x.streak && tr('score.streakCount', { count: x.streak })],
    [tr('score.failures'), x.failed && number.format(x.failed)],
    [tr('score.longest'), span(x.longest)],
    [tr('score.messages'), x.turns && number.format(x.turns)],
    [tr('score.files'), x.files && tr('score.lines', { count: x.files, added: x.added, removed: x.removed })],
    [tr('score.permissions'), (x.allowed || x.denied) && [x.allowed && tr('score.allowed', { count: x.allowed }), x.denied && tr('score.denied', { count: x.denied })].filter(Boolean).join(' · ')],
    [tr('nav.agents'), x.agents.count && tr('score.agents', { agents: x.agents.count, count: x.agents.actions, tokens: short.format(x.agents.tokens) })],
    [tr('score.cost'), x.cost && (x.cost.partial ? tr('score.costLeast', { cost: dollars(x.cost.usd) }) : dollars(x.cost.usd))],
  ]) {
    if (!value) continue
    const row = el('div', 'row')
    row.append(el('span', 'muted', name), el('span', '', value))
    facts.append(row)
  }
  if (x.cost) facts.append(el('p', 'hint', [tr('score.costNote'), x.cost.unknown && tr('score.costUnknown'), x.cost.partial && tr('score.costPartial')].filter(Boolean).join(' ')))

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
  title: () => tr('score.title'),
  open: () => loadScore(),
  data: () => [shown(app)?.id, score],
  draw: () => (score && score.id === shown(app)?.id ? scoreBoard(score) : [el('div', 'muted', tr('score.counting'))]),
}

/* Lo que lleva al marcador desde el panel de rendimiento */
const scoreEntry = () => item(tr('score.title'), tr('score.stats'), false, () => openPanel('score'))
