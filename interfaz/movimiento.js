'use strict'
/* Steerbar · movimiento
   Las nueve animaciones elegidas para la tarjeta, en nivel Sobrio: sin rebote y sin sonido. Cada
   función recibe los elementos que mueve y no sabe nada de sesiones ni de avisos.
   Solo se animan transform, translate y opacity. En bucle van el círculo de lo que está en
   marcha y el brillo de la frase, los dos en tarjeta.css, y nada más.
   Con los efectos de animación de Windows apagados quedan los fundidos: clase «calm» en <html>. */

const Move = (() => {
  const root = document.documentElement
  const OUT = 'cubic-bezier(.23,1,.32,1)'

  /* Muelle como opciones de Web Animations. visual: segundos hasta que parece llegar.
     bounce 0 es el nivel Sobrio. El Jugoso llevaba 0.3. */
  function spring(visual = 0.35, bounce = 0) {
    const z = Math.max(0.1, 1 - bounce), w = 2 * Math.PI / (visual * 1.2)
    const d = w * Math.sqrt(Math.max(1e-6, 1 - z * z))
    const at = t => z < 1
      ? 1 - Math.exp(-z * w * t) * (Math.cos(d * t) + z * w / d * Math.sin(d * t))
      : 1 - Math.exp(-w * t) * (1 + w * t)
    let end = visual
    while (end < 3 && Math.exp(-z * w * end) * (z < 1 ? 1 : 1 + w * end) > 0.003) end += 0.02
    const points = Array.from({ length: 41 }, (_, i) => i === 40 ? 1 : +at(end * i / 40).toFixed(4))
    return { duration: end * 1000, easing: `linear(${points.join()})`, fill: 'backwards' }
  }
  const GROW = spring(.35), PUSH = spring(.22), BARS = spring(.2)
  root.style.setProperty('--spring', BARS.easing)
  root.style.setProperty('--spring-ms', Math.round(BARS.duration) + 'ms')

  const reduced = matchMedia('(prefers-reduced-motion:reduce)')
  const obey = () => root.classList.toggle('calm', reduced.matches)
  reduced.addEventListener('change', obey)
  obey()
  const calm = () => root.classList.contains('calm')

  /* Sin movimiento queda solo la parte que es fundido.
     «backwards»: con la gráfica muy ocupada, Chromium puede dar por no empezada una animación durante
     un fotograma, y sin eso se vería ya en su sitio y luego volver atrás. */
  function play(e, frames, options) {
    const fill = options.fill ?? 'backwards'
    if (!calm()) return e.animate(frames, { ...options, fill })
    return e.animate(frames.opacity ? { opacity: frames.opacity } : [], { duration: frames.opacity ? 150 : 0, fill })
  }

  /* ---------- La tarjeta crece y encoge ---------- */

  const going = new WeakMap()        // el viaje que lleva cada elemento
  const fading = new WeakMap()
  const halt = e => { going.get(e)?.cancel(); going.delete(e) }
  /* How long until a piece looks settled in its place. The spring goes on a little longer, but it's no longer
     noticeable. */
  const settling = e => { const trip = going.get(e); return trip?.playState === 'running' ? Math.max(0, trip.effect.getTiming().duration * .65 - (trip.currentTime ?? 0)) : 0 }
  const travel = (e, y, timing) => { if (Math.abs(y) > .4) going.set(e, play(e, { translate: [`0 ${y}px`, '0 0'] }, timing)) }
  const box = e => e.getBoundingClientRect(), shows = e => e.getClientRects().length > 0
  const clamp = (x, low, high) => Math.min(high, Math.max(low, x))
  let scene = null                   // mientras cambia: lo que se veía antes y lo que se va
  const inside = e => (e.classList.contains('block') ? e.lastElementChild : null)
  const look = e => { const b = box(e); return { b, top: inside(e) ? box(inside(e)).top : b.top, bottom: b.bottom } }
  const still = (e, y, timing) => { for (const x of e.children) travel(x, y, timing) }     // lo de dentro no se mueve con el recorte

  /* Hace `change`, que toca lo de dentro de la tarjeta, y anima la diferencia sin animar alturas:
     - el papel negro son tres trozos; el de en medio se estira y los de las puntas se mueven,
     - cada pieza con data-m va de donde se veía a donde le toca ahora,
     - un bloque nuevo se destapa al paso de lo que tiene al lado.
     Si algo iba ya de camino sigue desde ahí. Con la clase «arriba» crece hacia arriba.
     landing: { id, from }, la fila que sale de un permiso: vuela desde el comando con su fondo.
     done: a lo que se avisa cuando todo ha llegado a su sitio. */
  let ending = 0
  function grow(stage, change, { timing = GROW, landing, done } = {}) {
    const card = stage.querySelector('.core'), list = card.querySelector('ul'), foot = card.querySelector('footer'), pin = card.querySelector('#pin-position'), up = stage.classList.contains('arriba')
    const paper = [...card.querySelector('.paper').children]
    const parts = () => [...stage.querySelectorAll('[data-m]')].filter(e => !e.classList.contains('leaving') && shows(e))
    const where = e => { let y = 0; for (let x = e; x; x = x.offsetParent) y += x.offsetTop; return y + ' ' + e.offsetHeight }

    const seats = new Map(parts().map(e => [e, where(e)])), was = new Map([...seats.keys()].map(e => [e, look(e)]))
    const seat = where(card), sheets = paper.map(box), listTop = shows(list) ? box(list).top : null, ghosts = [], gone = []
    scene = { was, ghosts, gone }
    change()
    scene = null
    for (const e of card.querySelectorAll('.leaving[id]:not([hidden])')) stay(e)
    const now = parts()
    if (!gone.length && seat === where(card) && now.length === seats.size && now.every(e => seats.get(e) === where(e))) return

    if (done) { clearTimeout(ending); ending = setTimeout(done, timing.duration + 20) }
    for (const e of now) { halt(e); if (inside(e)) [...e.children].forEach(halt) }
    for (const e of [...paper, pin]) halt(e)
    const is = new Map(now.map(e => [e, look(e)]))
    // Lo que se ha movido un borde de una pieza. null: antes no estaba
    const gap = (e, side) => {
      if (e !== list) return was.has(e) ? was.get(e)[side] - is.get(e)[side] : null
      const row = [...list.children].find(li => was.has(li))
      if (row) return gap(row, 'top')
      return listTop === null || !shows(list) ? null : listTop - box(list).top      // with no open tabs it isn't there
    }

    for (const e of now) {
      if (!was.has(e)) continue
      const top = gap(e, 'top')
      if (!inside(e)) { travel(e, top, timing); continue }
      const cut = Math.min(top, gap(e, 'bottom'))      // el borde de abajo tapa lo que aún no cabe
      travel(e, cut, timing)
      still(e, top - cut, timing)
    }

    // Los bloques nuevos, desde el lado que no se mueve hacia el que se aparta
    const stack = [...card.children].filter(e => e === list ? shows(list) : is.has(e)), order = up ? [...stack].reverse() : stack
    const [near, far, sign] = up ? ['top', 'bottom', 1] : ['bottom', 'top', -1]
    // With nothing beside it, the card's edge is what moves away: this happens when going from no tabs to a
    // conversation
    const lid = sheets[0].top - box(paper[0]).top, rim = up ? lid : sheets[2].bottom - box(paper[2]).bottom
    travel(pin, lid, timing)
    for (let i = 0, edge = 0; i < order.length;) {
      const old = gap(order[i], near)
      if (old !== null) { edge = old; i++; continue }
      const run = []
      while (i < order.length && gap(order[i], near) === null) run.push(order[i++])
      const high = run.reduce((h, e) => h + e.offsetHeight, 0), next = i < order.length ? gap(order[i], far) : rim
      const covered = clamp((next - edge) * sign, 0, high) / (high || 1)
      for (const e of run) {
        const cut = e.offsetHeight * covered * sign
        if (inside(e)) { travel(e, edge + cut, timing); still(e, -cut, timing) }
        else if (e !== list) travel(e, e === run[0] ? 0 : next, timing)      // the header and the footer, each with its own edge
        play(inside(e) ?? e, { opacity: [0, 1] }, { duration: 180, easing: 'ease-out' })
        edge += cut
      }
    }

    for (const g of ghosts) going.set(g, play(g, { translate: ['0 0', `0 ${-gap(list, 'top')}px`] }, timing))
    for (const e of now) {
      if (was.has(e) || !e.classList.contains('task')) continue
      if (landing?.from && landing.id === e.dataset.id && !calm()) {
        const r = box(e), trip = play(e, { translate: [`${landing.from.left - r.left + 10}px ${landing.from.top - r.top + 6}px`, '0 0'] }, timing)
        e.classList.add('landing')
        going.set(e, trip)
        trip.onfinish = trip.oncancel = () => e.classList.remove('landing')
        e.animate({ opacity: [1, 1, 0] }, { duration: timing.duration, pseudoElement: '::before' })
        continue
      }
      let below = e.nextElementSibling
      while (below && !was.has(below)) below = below.nextElementSibling
      travel(e, gap(below ?? foot, 'top') ?? 0, timing)
      play(e, { opacity: [0, 1], transform: ['translateY(8px)', 'none'] }, { duration: 220, delay: timing.duration * .3, easing: OUT, fill: 'backwards' })
    }

    paper.forEach((e, i) => {
      const a = sheets[i], b = box(e)
      if (i !== 1) return travel(e, a.top - b.top, timing)
      if (Math.abs(a.top - b.top) + Math.abs(a.height - b.height) > .4) going.set(e, play(e, { transform: [`translateY(${a.top - b.top}px) scaleY(${a.height / b.height})`, 'none'] }, timing))
    })

    // Lo que se va se despide donde estaba, y lo de al lado lo va tapando
    const children = [...card.children]
    for (const e of was.keys()) if (e.hidden && e.classList.contains('block')) gone.push([e, e])
    for (const [e, of] of gone) {
      const at = children.indexOf(of), beside = up ? children.slice(0, at).reverse() : children.slice(at + 1), seen = was.get(of)
      const shift = gap(beside.find(x => stack.includes(x)) ?? list, up ? 'bottom' : 'top') ?? 0
      leave(e, seen, clamp(-shift * sign, 0, seen.b.height) * sign, timing)
    }
  }

  /* Un aviso ocupa el sitio de otro. El viejo pasa a un bloque suelto, que se va como los demás */
  function swap(block, next) {
    if (!scene?.was.has(block)) return block.replaceChildren(next)
    const old = document.createElement('div')
    old.className = block.className + ' leaving'
    old.ariaHidden = 'true'
    old.append(...block.children)
    block.append(next)
    block.after(old)
    scene.gone.push([old, block])
    play(next, { opacity: [0, 1] }, { duration: 180, delay: 60, easing: 'ease-out', fill: 'backwards' })
  }

  /* Se despide desde donde se la ve, aunque fuera de camino */
  function leave(e, { b, top }, cut, timing) {
    const c = box(e.closest('.core'))
    for (const x of [e, ...e.children]) halt(x)
    Object.assign(e.style, { left: b.left - c.left + 'px', width: b.width + 'px' }, e.closest('.arriba') ? { bottom: c.bottom - b.bottom + 'px' } : { top: b.top - c.top + 'px' })
    e.classList.add('leaving')
    const y = top - look(e).top
    if (cut) going.set(e, play(e, { translate: ['0 0', `0 ${cut}px`] }, timing))
    if (cut || Math.abs(y) > .4) for (const x of e.children) going.set(x, play(x, { translate: [`0 ${y}px`, `0 ${y - cut}px`] }, timing))
    const out = play(e, { opacity: [1, 0] }, { duration: 140, easing: 'ease-out', fill: 'forwards' })
    fading.set(e, out)
    out.onfinish = () => (e.id ? stay(e) : e.remove())
  }
  function stay(e) {
    for (const x of [e, ...e.children]) halt(x)
    fading.get(e)?.cancel()
    e.classList.remove('leaving')
    Object.assign(e.style, { top: '', bottom: '', left: '', width: '' })
  }

  /* ---------- The tab row ---------- */

  let rowing = []                    // the row's running animations
  const rising = new WeakMap()
  const span = e => { const s = getComputedStyle(e); return { width: parseFloat(s.width), margin: parseFloat(s.marginRight), pad: parseFloat(s.paddingLeft), opacity: +s.opacity } }
  const isGap = e => e.classList.contains('tab-gap')

  /* Runs `change`, which adds, removes or changes what is in the row, and takes each item from the width it had
     to the one it should have. They all move at once and each in its place: nothing overlaps or jumps. A
     removed item leaves a gap holding its copy, which closes while its neighbours take the space. `bye`
     receives the removed item and its copy, and returns how long it takes to dissolve: until then the row
     doesn't move. */
  function row(line, change, bye) {
    const items = () => [...line.children].filter(shows)
    const was = new Map(items().map(e => [e, span(e)])), before = [...was.keys()].filter(e => !isGap(e))
    // The arrow and the permissions are styled by id, which the copy can't have
    const looks = new Map(before.filter(e => e.id).map(e => { const s = getComputedStyle(e); return [e, { height: s.height, padding: s.padding, color: s.color, backgroundColor: s.backgroundColor, borderRadius: s.borderRadius }] }))
    change()
    const fresh = new Set(before.filter(e => rising.get(e)?.playState === 'running'))      // they were still coming in
    for (const a of rowing) a.cancel()
    rowing = []
    if (!was.size || calm()) return line.querySelectorAll('.tab-gap').forEach(e => e.remove())

    const now = items().filter(e => !isGap(e)), at = performance.now()
    let last = null
    for (const e of [...was.keys()]) {
      // When quickly returning to another agent, the remaining gap stays behind the item it had in front
      if (isGap(e) && last) last.after(e)
      if (isGap(e) || now.includes(e)) { last = e; continue }
      const ghost = e.cloneNode(true), tab = e.classList.contains('tab'), gap = document.createElement('div')
      ghost.removeAttribute('id')
      ghost.hidden = false
      ghost.inert = true
      ghost.className = 'tab-exit' + (tab && e.classList.contains('on') ? ' on' : '')
      Object.assign(ghost.style, looks.get(e))
      gap.className = 'tab-gap'
      gap.ariaHidden = 'true'
      gap.append(ghost)
      if (last) last.after(gap); else line.prepend(gap)
      gap.until = at + bye(e, ghost)
      // Another one takes its exact place: when changing agent, or when starting the one that hadn't been
      // started
      const heir = now[before.indexOf(e)]
      if (tab && gap.until === at && heir?.classList.contains('tab') && !was.has(heir)) {
        gap.remove()
        was.set(heir, was.get(e))
        play(heir.firstElementChild, { opacity: [0, 1] }, { duration: 180, easing: 'ease-out' })
        last = heir
        continue
      }
      was.set(gap, was.get(e))
      last = gap
    }

    const gaps = [...line.querySelectorAll('.tab-gap')], none = { width: 0, margin: -parseFloat(getComputedStyle(line).columnGap), pad: 0 }
    for (const e of gaps) e.hidden = true
    const to = new Map(now.map(e => [e, span(e)]))
    for (const e of gaps) { e.hidden = false; to.set(e, none) }
    const far = (a, b) => Math.abs(a.width - b.width) + Math.abs(a.margin - b.margin) > .4
    if (![...to].some(([e, b]) => far(was.get(e) ?? none, b))) return gaps.forEach(e => e.remove())

    // A gap that is empty too early means it was interrupted: there is nothing to wait for
    const delay = Math.max(0, ...gaps.map(e => (e.firstChild ? e.until - at : 0))), timing = { ...spring(delay ? .4 : .3), delay }
    for (const [e, b] of to) {
      const a = was.get(e) ?? none, px = k => [a[k] + 'px', b[k] + 'px'], born = !isGap(e) && (!was.has(e) || fresh.has(e))
      const frames = { minWidth: px('width'), maxWidth: px('width'), marginRight: px('margin'), paddingInline: px('pad') }
      if (born) frames.overflow = ['clip', 'clip']      // while it is narrow, its title doesn't stick out
      const trip = play(e, frames, timing)
      rowing.push(trip)
      if (isGap(e)) {
        trip.onfinish = () => e.remove()
        if (e.firstChild && e.until <= at) rowing.push(play(e, { opacity: [a.opacity, 0] }, { duration: 160, delay, easing: 'ease-out', fill: 'both' }))
      } else if (born) {
        const rise = play(e, [{ opacity: was.has(e) ? a.opacity : 0 }, {}], { duration: 200, delay, easing: 'ease-out' })
        rising.set(e, rise)
        rowing.push(rise)
      }
    }
  }

  /* La pregunta siguiente entra por la derecha; la anterior, si vuelves, por la izquierda */
  function turn(block, next, back) {
    const old = block.lastElementChild, x = back ? -28 : 28
    old.classList.add('old')
    block.append(next)
    play(old, { opacity: [1, 0], transform: ['none', `translateX(${-x}px)`] }, { duration: 130, easing: 'ease-out', fill: 'forwards' }).onfinish = () => old.remove()
    play(next, { opacity: [0, 1], transform: [`translateX(${x}px)`, 'none'] }, { duration: 260, delay: 70, easing: OUT, fill: 'backwards' })
  }

  /* Un panel se abre y se cierra con un fundido corto */
  function toggle(e, on, up) {
    if (e.dataset.on === String(on)) return
    e.dataset.on = on
    fading.get(e)?.cancel()
    const away = `translateY(${up ? 8 : -8}px)`
    if (on) { e.hidden = false; fading.set(e, play(e, { opacity: [0, 1], transform: [away, 'none'] }, { duration: 200, easing: OUT })); return }
    const out = play(e, { opacity: [1, 0], transform: ['none', away] }, { duration: 120, easing: 'ease-out' })
    fading.set(e, out)
    out.onfinish = () => { e.hidden = true }
  }

  /* ---------- 1. Acción terminada ---------- */

  const CLOSE = 220
  const until = new WeakMap(), due = new WeakMap()

  /* Cambia el estado de una fila: now → done (✓), bad (✕) o no. El círculo se cierra desde donde iba. */
  function mark(li, { text, state, note = '' }) {
    const old = li.dataset.state, spin = li.querySelector('.spin')
    li.querySelector('.text').textContent = li.title = text
    li.querySelector('.note').textContent = note
    if (old === state) return
    if (old === 'now') {
      const m = new DOMMatrix(getComputedStyle(spin).transform)
      spin.style.transform = `rotate(${Math.atan2(m.b, m.a)}rad)`
      until.set(li, performance.now() + CLOSE)
    } else spin.style.transform = ''
    li.className = 'task ' + state
    li.dataset.state = state
    if (old === 'now' && state === 'bad') play(li, { transform: ['none', 'translateX(-3px)', 'translateX(3px)', 'translateX(-2px)', 'none'] }, { duration: CLOSE, composite: 'add' })
  }

  /* Pone las filas de `rows` ({ id, text, state, note }). Cada una conserva su elemento mientras
     siga en la lista, y por eso se la ve subir. Si entra una nueva justo cuando otra acaba,
     devuelve los milisegundos que hay que esperar: la siguiente empuja cuando la anterior ya
     ha sacado su ✓. */
  function list(ul, rows, make, fresh) {
    if (fresh) ul.replaceChildren()
    const have = new Map([...ul.children].map(li => [li.dataset.id, li])), keep = new Set(rows.map(r => r.id))
    for (const r of rows) if (have.has(r.id)) mark(have.get(r.id), r)
    if (have.size && rows.some(r => !have.has(r.id))) {
      if (!due.get(ul)) due.set(ul, Math.max(0, ...[...have.values()].map(li => until.get(li) ?? 0)))
      const left = due.get(ul) - performance.now()
      if (left > 0) return left
    }
    due.delete(ul)
    for (const [id, li] of have) if (!keep.has(id)) drop(li)
    rows.forEach((r, i) => {
      let li = have.get(r.id)
      if (!li) { li = make(); li.dataset.id = r.id; mark(li, r) }
      if (ul.children[i] !== li) ul.insertBefore(li, ul.children[i] ?? null)
    })
    return 0
  }

  /* Queda una copia donde se la veía, que se borra mientras sube con las demás */
  function drop(li) {
    const card = li.closest('.core'), a = scene?.was.get(li)?.b ?? box(li), c = box(card), up = !!li.closest('.arriba'), ghost = li.cloneNode(true)
    li.remove()
    ghost.removeAttribute('data-m')
    ghost.classList.add('ghost')
    ghost.ariaHidden = 'true'
    Object.assign(ghost.style, { left: a.left - c.left + 'px', width: a.width + 'px' }, up ? { bottom: c.bottom - a.bottom + 'px' } : { top: a.top - c.top + 'px' })
    card.append(ghost)
    scene?.ghosts.push(ghost)
    play(ghost, { opacity: [1, 0] }, { duration: 160, easing: OUT, fill: 'forwards' }).onfinish = () => ghost.remove()
  }

  /* ---------- 3. Pensando y escribiendo ---------- */

  const talk = new WeakMap()

  /* Cambia la frase: la vieja sube y la nueva entra por debajo, con la letra más grande que quepa
     en una línea. Si llegan muy seguidas espera, para que dé tiempo a leerlas. */
  function phrase(line, text, live = false) {
    const t = talk.get(line) ?? { text: null, free: 0, timer: 0 }
    talk.set(line, t)
    clearTimeout(t.timer)
    if (text === t.text) return void line.lastElementChild?.classList.toggle('live', live)
    const left = t.free - performance.now()
    if (left > 0) { t.timer = setTimeout(phrase, left, line, text, live); return }
    t.text = text
    t.free = performance.now() + 450
    while (line.children.length > 1) line.firstElementChild.remove()
    const old = line.firstElementChild, next = document.createElement('span')
    next.textContent = text
    next.classList.toggle('live', live)
    line.append(next)
    const fits = line.clientWidth / next.scrollWidth
    if (fits > 0 && fits < 1) next.style.fontSize = Math.max(15, Math.floor(190 * fits) / 10) + 'px'
    if (!old) return
    old.ariaHidden = 'true'
    play(old, { transform: ['none', 'translateY(-90%)'], opacity: [1, 0] }, { duration: 160, easing: OUT, fill: 'forwards' }).onfinish = () => old.remove()
    play(next, { transform: ['translateY(90%)', 'none'], opacity: [0, 1] }, { duration: 220, easing: OUT })
  }

  /* ---------- 4. Subagentes y contexto ---------- */

  /* Cifras que ruedan. La transición está en tarjeta.css (.num) */
  function roll(e, value) {
    const s = String(value)
    if (e.dataset.value === s) return
    e.dataset.value = s
    while (e.children.length < s.length) { const d = document.createElement('span'); d.textContent = '0\n1\n2\n3\n4\n5\n6\n7\n8\n9'; e.prepend(d) }
    while (e.children.length > s.length) e.firstElementChild.remove()
    ;[...e.children].forEach((d, i) => { d.style.transform = `translateY(${-s[i] * 10}%)` })
  }

  /* Un punto por subagente, uno detrás de otro */
  function dots(e, count) {
    while (e.children.length > count) e.lastElementChild.remove()
    for (let i = 0; e.children.length < count; i++) {
      e.append(document.createElement('i'))
      play(e.lastElementChild, { opacity: [0, 1], transform: ['scale(.2)', 'none'] }, { ...spring(.3), delay: i * 90, fill: 'backwards' })
    }
  }

  /* ---------- 5. Mensaje enviado ---------- */

  /* El texto vuela del cuadro a la tarjeta. Vuela una copia por encima de todo, en `air`, hasta
     donde estará la burbuja cuando la tarjeta acabe de crecer. */
  function fly(bubble, from, air) {
    if (calm()) return
    let x = 0, y = 0
    for (let e = bubble; e && e !== air.parentElement; e = e.offsetParent) { x += e.offsetLeft; y += e.offsetTop }
    const a = box(air), copy = bubble.cloneNode(true), way = spring(.4)
    Object.assign(copy.style, { left: x + 'px', top: y + 'px', width: bubble.offsetWidth + 1 + 'px' })
    air.append(copy)
    bubble.style.visibility = 'hidden'
    copy.animate({ transform: [`translate(${from.left - a.left - x - 14}px,${from.top - a.top - y + 4}px)`, 'none'] }, way).onfinish = () => { copy.remove(); bubble.style.visibility = '' }
    play(bubble.nextElementSibling, { opacity: [0, 1] }, { duration: 180, delay: 300, fill: 'backwards' })
  }
  const launch = arrow => play(arrow, { transform: ['none', 'translateY(-26px)', 'translateY(26px)', 'none'], offset: [0, .45, .46, 1] }, { duration: 320, easing: OUT })

  /* ---------- 6 y 7. Permitir y Siempre ---------- */

  /* El color nace donde pulsas y se come a los otros botones. `look`: yes o no */
  function fill(buttons, e, look, text) {
    const c = box(buttons), b = box(e?.currentTarget ?? buttons.lastElementChild)
    const x = e?.clientX ? e.clientX - c.left : b.left - c.left + b.width / 2, y = e?.clientX ? e.clientY - c.top : c.height / 2
    const r = Math.ceil(Math.hypot(Math.max(x, c.width - x), Math.max(y, c.height - y)))
    const cover = document.createElement('div'), drop = document.createElement('i'), label = document.createElement('span')
    cover.className = 'cover ' + look
    label.textContent = text
    Object.assign(drop.style, { left: x - r + 'px', top: y - r + 'px', width: 2 * r + 'px', height: 2 * r + 'px' })
    cover.append(drop, label)
    buttons.append(cover)
    play(drop, { transform: ['scale(0)', 'none'] }, { duration: 340, easing: 'cubic-bezier(.3,.5,.4,1)' })
    play(label, { opacity: [0, 1] }, { duration: 160, delay: 120, fill: 'backwards' })
  }

  /* Se llena mientras lo aprietas y se vacía si sueltas. Al llenarse llama a `done`.
     `layer` es la capa de color, con la misma etiqueta dentro. `can` se pregunta al apretar y otra
     vez al llenarse: si el botón ha dejado de estar en su sitio, no le llega que lo has soltado. */
  function hold(button, layer, can, done, time = 900) {
    const how = { duration: time, fill: 'both' }
    const both = [layer.animate({ transform: ['translateX(-101%)', 'none'] }, how), layer.firstElementChild.animate({ transform: ['translateX(101%)', 'none'] }, how)]
    let full = false
    for (const a of both) a.pause()
    const press = () => {
      if (full || !can()) return
      button.classList.add('held')
      for (const a of both) { a.playbackRate = 1; a.play() }
    }
    const release = () => {
      if (full || !button.classList.contains('held')) return
      button.classList.remove('held')
      for (const a of both) if (a.currentTime > 1) { a.playbackRate = -time / 200; a.play() } else { a.pause(); a.currentTime = 0 }
    }
    both[0].onfinish = () => {
      if (both[0].playbackRate < 0) return
      if (!can()) return release()
      full = true
      button.classList.remove('held')
      done({ currentTarget: button })
    }
    // Si llegara a la tarjeta, mover un poco el ratón empezaría a arrastrarla y la soltaría
    button.addEventListener('pointerdown', e => { e.stopPropagation(); if (e.button === 0) { button.setPointerCapture(e.pointerId); press() } })
    for (const type of ['pointerup', 'pointercancel', 'blur', 'keyup']) button.addEventListener(type, release)
    button.addEventListener('keydown', e => { if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); if (!e.repeat) press() } })
    button.addEventListener('contextmenu', e => e.preventDefault())
  }

  /* ---------- 8 y 9. Permiso y ha terminado ---------- */

  let laps = []

  /* La luz da una vuelta al borde cuando la tarjeta ya ha crecido, y al terminar lo deja
     encendido. El color es --light. Si llega otra, sustituye a la que hubiera. */
  function light(card) {
    const lap = { duration: 900, delay: 280, easing: 'cubic-bezier(.45,.05,.35,1)' }, ring = card.querySelector('.light')
    for (const a of laps) a.cancel()
    laps = [card.querySelector('.halo').animate({ opacity: [0, .85, 0] }, { duration: 1100, delay: 280, pseudoElement: '::after' })]
    if (calm()) return
    laps.push(ring.animate({ opacity: [0, 1, 1, 0] }, lap), ring.animate({ rotate: ['0deg', '360deg'] }, { ...lap, pseudoElement: '::before' }))
    for (const e of card.querySelector('.paper').children) laps.push(e.animate([{ offset: 0, opacity: 0 }, { offset: .7, opacity: 0 }], { duration: 1180, fill: 'backwards', pseudoElement: '::after' }))
  }

  /* La primera vez que se usa un efecto, la gráfica tarda un tercio de segundo en prepararlo, y
     después lo guarda. Se le enseñan al abrir, casi transparentes, para que el primer permiso no
     llegue a trompicones. */
  function warm(card) {
    const faint = { opacity: [.004, .004] }, ring = card.querySelector('.light')
    card.style.setProperty('--light', '#fff')
    if (!calm()) {
      ring.animate(faint, 500)
      ring.animate({ rotate: ['0deg', '360deg'] }, { duration: 500, pseudoElement: '::before' })
    }
    for (const e of [card.querySelector('.halo'), ...card.querySelector('.paper').children]) e.animate(faint, { duration: 500, pseudoElement: '::after' })
  }

  const sealed = new WeakSet()

  /* El sello redondo crece y dentro se dibuja el ✓. Una sola vez, aunque se redibuje lo de al lado */
  function seal(e) {
    if (sealed.has(e)) return
    sealed.add(e)
    play(e, { opacity: [0, 1], transform: ['scale(.4)', 'none'] }, spring(.35))
    setTimeout(() => e.classList.add('drawn'), calm() ? 0 : 110)
  }

  return { spring, grow, settling, row, swap, turn, toggle, list, mark, phrase, roll, dots, fly, launch, fill, hold, light, warm, seal, PUSH }
})()
