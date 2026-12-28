'use strict'
/* Steerbar · rendimiento
   Tokens por segundo y en qué se va el tiempo. Los tokens de un paso terminado los dice el agente.
   Los del que está a medias se estiman con lo que lleva escrito y con la media de los
   anteriores, así que el número en vivo es aproximado y se corrige al acabar cada paso. */

const phases = () => [
  { id: 'think', color: '#9887ef' },
  { id: 'write', color: '#e76624' },
  { id: 'tool', color: '#338ced' },
  { id: 'you', color: '#d28e05' },
  { id: 'wait', color: '#6b6b6b' },
].map(p => ({ ...p, name: tr('phase.' + p.id), limit: tr('limit.' + p.id) }))
const SPAN = 120             // segundos que enseña la curva
const WINDOW = 2000          // tramo con el que se mide la velocidad
const TICK = 250

const clamp = (x, low, high) => Math.min(high, Math.max(low, x))
const sum = (list, f) => list.reduce((x, i) => x + f(i), 0)

/* Lo que suele ir Claude: tokens por segundo y letras por token */
function habits(steps) {
  const last = steps.slice(-12), plain = last.filter(s => s.think < 300 && s.chars > 40)
  const time = sum(last, s => s.ms - s.wait), tokens = sum(plain, s => s.tokens)
  return {
    speed: time > 0 ? clamp(sum(last, s => s.tokens) / time * 1000, 5, 400) : 50,
    ratio: tokens > 0 ? clamp(sum(plain, s => s.chars) / tokens, 1.5, 6) : 3,
  }
}

/* Cada sesión lleva su cuenta aunque nadie la mire: la curva ya está cuando se abre el panel */
function measure(s, now) {
  const pace = s.pace, m = s.meter ??= { total: 0, speed: 0, line: [], marks: new Map(), at: 0 }
  if (!pace) return m
  const { speed, ratio } = habits(pace.steps), pens = s.online ? s.pens ?? [] : []
  let going = 0, writing = 0
  for (const p of pens) {
    const marks = m.marks.get(p.id) ?? []
    marks.push([now, p.chars])
    while (now - marks[0][0] > WINDOW) marks.shift()
    m.marks.set(p.id, marks)
    const [[from, chars]] = marks
    going += p.since ? speed : now > from ? (p.chars - chars) / ratio / (now - from) * 1000 : 0
    writing += p.chars / ratio + (p.think + (p.since ? now - p.since : 0)) / 1000 * speed
  }
  for (const id of m.marks.keys()) if (!pens.some(p => p.id === id)) m.marks.delete(id)
  m.speed = going
  m.total = Math.max(m.total, pace.tokens + writing)   // el contador nunca baja
  if (now - m.at >= 1000) {
    m.at = now
    m.line = [...m.line, { speed: going, phase: s.online ? pace.phase : '' }].slice(-SPAN)
  }
  return m
}

/* Milisegundos de cada fase en el turno, contando la que está en marcha */
function spentIn(s, now) {
  const spent = { ...s.pace.spent }
  if (s.pace.phase && s.online) spent[s.pace.phase] = (spent[s.pace.phase] ?? 0) + Math.max(0, now - s.pace.at)
  return spent
}

/* ---------- Panel ---------- */

/* Se dibuja una vez y después solo se cambian los números: así la curva no parpadea y el
   ratón puede quedarse encima */
function paceBoard() {
  const PHASES = phases()
  const svg = (tag, attrs) => { const e = document.createElementNS('http://www.w3.org/2000/svg', tag); for (const k in attrs) e.setAttribute(k, attrs[k]); return e }
  const box = el('div', 'pace'), now = el('b', 'big'), total = el('span'), hint = el('div', 'muted'), facts = el('div', 'muted'), limit = el('div', 'limit')
  const top = el('div', 'row'), left = el('div'), right = el('div', 'right')
  left.append(now, el('span', 'muted', tr('meter.speed')))
  right.append(total, el('span', 'muted', tr('meter.written')))
  top.append(left, right)

  const chart = svg('svg', { class: 'curve', viewBox: `0 0 ${SPAN - 1} 40`, preserveAspectRatio: 'none', role: 'img', 'aria-label': tr('meter.chart') })
  const area = svg('path', { class: 'area' }), curve = svg('path', { class: 'path' }), cross = svg('path', { class: 'cross' })
  chart.append(area, curve, cross)
  let line = [], pointed = -1, metered = ''
  const at = i => SPAN - line.length + i
  const read = () => {
    const point = line[pointed - (SPAN - line.length)]
    cross.setAttribute('d', point ? `M${pointed} 0V40` : '')
    hint.textContent = point ? tr('meter.point', { seconds: SPAN - 1 - pointed, speed: point.speed }) : tr('meter.recent')
  }
  chart.addEventListener('pointermove', e => { const r = chart.getBoundingClientRect(); pointed = Math.round((e.clientX - r.x) / r.width * (SPAN - 1)); read() })
  chart.addEventListener('pointerleave', () => { pointed = -1; read() })

  const bar = el('div', 'bar'), legend = el('div', 'legend')
  const parts = PHASES.map(p => {
    const piece = el('i'), entry = el('div'), dot = el('i'), time = el('span', 'muted')
    piece.style.background = dot.style.background = p.color
    entry.append(dot, p.name, time)
    bar.append(piece)
    legend.append(entry)
    return { ...p, piece, entry, time }
  })
  const meters = el('div', 'meters')
  box.append(top, chart, hint, facts, el('div', 'sub muted', tr('meter.turn')), limit, bar, legend, meters)

  function update(s, limits) {
    const time = Date.now(), m = measure(s, time)
    now.textContent = number.format(m.speed)
    total.textContent = number.format(m.total)
    line = m.line
    const working = line.filter(x => x.speed > 0), peak = Math.max(...working.map(x => x.speed), 0), high = Math.max(peak * 1.1, 40)
    const points = line.map((x, i) => `${at(i)} ${(39 - x.speed / high * 36).toFixed(1)}`)
    curve.setAttribute('d', points.length > 1 ? 'M' + points.join('L') : '')
    area.setAttribute('d', points.length > 1 ? `M${at(0)} 40L${points.join('L')}L${SPAN - 1} 40Z` : '')
    read()
    const slow = Math.max(0, ...(s.pace?.steps ?? []).filter(x => time - x.at < 60000).map(x => x.ms))
    facts.textContent = !working.length ? tr('meter.noData') : [tr('meter.average', { speed: sum(working, x => x.speed) / working.length }), tr('meter.peak', { speed: peak }), slow >= 1000 && tr('meter.slow', { time: clock(slow) })].filter(Boolean).join(' · ')

    const spent = s.pace ? spentIn(s, time) : {}, whole = sum(PHASES, p => spent[p.id] ?? 0)
    for (const p of parts) {
      const part = spent[p.id] ?? 0
      p.piece.style.flexGrow = whole ? part / whole : 0
      p.piece.hidden = p.entry.hidden = part < 500
      p.piece.title = p.name + ' · ' + clock(part)
      p.time.textContent = clock(part)
    }
    const minute = line.slice(-60).filter(x => x.phase), counts = PHASES.map(p => [p, minute.filter(x => x.phase === p.id).length]).sort((x, y) => y[1] - x[1])
    limit.textContent = !whole ? tr('meter.notStarted') : minute.length < 5 || !s.pace.phase ? '' : tr('meter.slowest', { phase: counts[0][0].limit, percent: Math.round(counts[0][1] / minute.length * 100) })
    limit.hidden = !limit.textContent

    const names = { five_hour: tr('meter.five'), seven_day: tr('meter.week') }, name = APPS[appOf(s)].name
    const rows = limits.map(l => [names[l.kind] ?? l.kind.replaceAll('_', ' '), l.percentUsed, [l.resetsAt && tr('meter.reset', { time: when.format(new Date(l.resetsAt)) }), l.old && tr('meter.stale')].filter(Boolean).join(' · ')])
    if (s.context?.percent != null) rows.unshift([tr('meter.conversation'), s.context.percent, tr('meter.summary', { name })])
    if (!limits.length) rows.push([tr('meter.limits'), null, tr('meter.unknown', { name })])
    const sig = JSON.stringify(rows)
    if (sig === metered) return
    metered = sig
    meters.replaceChildren(...rows.map(([name, percent, note]) => {
      const e = el('div', 'meter' + (percent >= 95 ? ' full' : percent >= 80 ? ' high' : '')), head = el('div', 'row'), track = el('div', 'track'), fill = el('i')
      head.append(name, el('span', '', percent == null ? '–' : Math.round(percent) + tr('meter.unit')))
      fill.style.width = clamp(percent ?? 0, 0, 100) + '%'
      track.append(fill)
      e.append(head, track, el('div', 'muted', note))
      return e
    }))
  }
  return { box, update }
}
