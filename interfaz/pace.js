'use strict'
/* Steerbar · rendimiento
   Tokens por segundo y en qué se va el tiempo. Los tokens de un paso terminado los dice el agente.
   Los del que está a medias se estiman con lo que lleva escrito y con la media de los
   anteriores, así que el número en vivo es aproximado y se corrige al acabar cada paso. */

const PHASES = [
  { id: 'think', name: 'Pensar', color: '#9887ef', limit: 'pensar' },
  { id: 'write', name: 'Escribir', color: '#e76624', limit: 'escribir' },
  { id: 'tool', name: 'Herramientas', color: '#338ced', limit: 'las herramientas' },
  { id: 'you', name: 'Esperarte', color: '#d28e05', limit: 'esperarte a ti' },
  { id: 'wait', name: 'Arrancar', color: '#6b6b6b', limit: 'que conteste el servidor' },
]
const SPAN = 120             // segundos que enseña la curva
const WINDOW = 2000          // tramo con el que se mide la velocidad
const TICK = 250

const number = new Intl.NumberFormat('es-ES', { useGrouping: 'always', maximumFractionDigits: 0 })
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
  const svg = (tag, attrs) => { const e = document.createElementNS('http://www.w3.org/2000/svg', tag); for (const k in attrs) e.setAttribute(k, attrs[k]); return e }
  const box = el('div', 'pace'), now = el('b', 'big'), total = el('span'), hint = el('div', 'muted'), facts = el('div', 'muted'), limit = el('div', 'limit')
  const top = el('div', 'row'), left = el('div'), right = el('div', 'right')
  left.append(now, el('span', 'muted', ' tokens/s'))
  right.append(total, el('span', 'muted', ' escritos'))
  top.append(left, right)

  const chart = svg('svg', { class: 'curve', viewBox: `0 0 ${SPAN - 1} 40`, preserveAspectRatio: 'none', role: 'img', 'aria-label': 'Tokens por segundo en los dos últimos minutos' })
  const area = svg('path', { class: 'area' }), curve = svg('path', { class: 'path' }), cross = svg('path', { class: 'cross' })
  chart.append(area, curve, cross)
  let line = [], pointed = -1, metered = ''
  const at = i => SPAN - line.length + i
  const read = () => {
    const point = line[pointed - (SPAN - line.length)]
    cross.setAttribute('d', point ? `M${pointed} 0V40` : '')
    hint.textContent = point ? `Hace ${SPAN - 1 - pointed} s · ${number.format(point.speed)} tokens/s` : 'Los dos últimos minutos'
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
  box.append(top, chart, hint, facts, el('div', 'sub muted', 'En qué se va este turno'), limit, bar, legend, meters)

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
    facts.textContent = !working.length ? 'Todavía sin datos' : [`Media ${number.format(sum(working, x => x.speed) / working.length)}`, `Pico ${number.format(peak)}`, slow >= 1000 && `Paso más lento del último minuto ${clock(slow)}`].filter(Boolean).join(' · ')

    const spent = s.pace ? spentIn(s, time) : {}, whole = sum(PHASES, p => spent[p.id] ?? 0)
    for (const p of parts) {
      const part = spent[p.id] ?? 0
      p.piece.style.flexGrow = whole ? part / whole : 0
      p.piece.hidden = p.entry.hidden = part < 500
      p.piece.title = p.name + ' · ' + clock(part)
      p.time.textContent = clock(part)
    }
    const minute = line.slice(-60).filter(x => x.phase), counts = PHASES.map(p => [p, minute.filter(x => x.phase === p.id).length]).sort((x, y) => y[1] - x[1])
    limit.textContent = !whole ? 'Aún no ha empezado ninguno.' : minute.length < 5 || !s.pace.phase ? '' : `Lo que más tarda ahora: ${counts[0][0].limit}, ${Math.round(counts[0][1] / minute.length * 100)}\u00a0%`
    limit.hidden = !limit.textContent

    const names = { five_hour: 'Sesión de 5 horas', seven_day: 'Esta semana' }, name = APPS[appOf(s)].name
    const rows = limits.map(l => [names[l.kind] ?? l.kind.replaceAll('_', ' '), l.percentUsed, [l.resetsAt && 'Se reinicia el ' + when.format(new Date(l.resetsAt)), l.old && 'Ya será más: después ha trabajado otra conversación'].filter(Boolean).join(' · ')])
    if (s.context?.percent != null) rows.unshift(['Contexto de la conversación', s.context.percent, `Al llenarse, ${name} la resume y sigue`])
    if (!limits.length) rows.push(['Límites de tu cuenta', null, name + ' aún no los ha dicho'])
    const sig = JSON.stringify(rows)
    if (sig === metered) return
    metered = sig
    meters.replaceChildren(...rows.map(([name, percent, note]) => {
      const e = el('div', 'meter' + (percent >= 95 ? ' full' : percent >= 80 ? ' high' : '')), head = el('div', 'row'), track = el('div', 'track'), fill = el('i')
      head.append(name, el('span', '', percent == null ? '–' : Math.round(percent) + '\u00a0%'))
      fill.style.width = clamp(percent ?? 0, 0, 100) + '%'
      track.append(fill)
      e.append(head, track, el('div', 'muted', note))
      return e
    }))
  }
  return { box, update }
}
const when = new Intl.DateTimeFormat('es-ES', { weekday: 'long', hour: '2-digit', minute: '2-digit' })
