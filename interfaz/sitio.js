'use strict'
/* Steerbar · dónde está la tarjeta
   La ventana ocupa todo el alto de la pantalla y la tarjeta se coloca dentro. Así puede crecer
   hacia arriba cuando está abajo, sin que la ventana dé un salto. De lado a lado se mueve la
   ventana entera, que siempre la lleva en medio. */

const EDGE = 8               // lo que se separa, como poco, del borde de la pantalla
const DOCK = 12              // margen de ambos arrastres, en píxeles lógicos (place.rs)
const BESIDE = 46 + 8        // ancho de la barra y su separación del cuerpo
const reduced = matchMedia('(prefers-reduced-motion:reduce)')
const spot = { edge: 0, up: false }   // distancia al borde de arriba o, si crece hacia arriba, al de abajo
let from = null, held = false, sliding = null
let travel = null
const pinPosition = $('pin-position')
let fixedPosition = false

function showPin(fixed) {
  fixedPosition = fixed
  pinPosition.setAttribute('aria-pressed',String(fixed))
  pinPosition.title = pinPosition.ariaLabel = fixed ? tr('nav.unpin') : tr('nav.pin')
  core.style.cursor = ''
}

pinPosition.addEventListener('click', async () => {
  if (travel || adjusting || pinPosition.disabled) return
  const fixed = !fixedPosition
  if (!shell) return showPin(fixed)
  pinPosition.disabled = true
  const r = await api('/ui/shell', {action:'fix-position', fixed})
  if (r.ok && r.fixed === fixed) showPin(fixed)
  else pinPosition.title = r.reason || tr('error.pin')
  pinPosition.disabled = false
})

// Al escribir varias líneas cambia el alto del cuadro. El espacio de la
// barra incluye la separación real entre el cuadro y la tarjeta.
function chatSpace() {
  const bar = $('lower'), height = bar.offsetHeight
  if (!height) return 0
  const style = getComputedStyle(bar)
  return height + parseFloat(style.marginTop) + parseFloat(style.marginBottom)
}

function chatAbove(above, below, space) {
  if (!space) return above > below
  if (spot.up) return above >= space || below < space
  return below < space && above >= space
}

/* Si con lo que se ha desplegado no cabe, se aparta lo justo, y al recogerse vuelve a su sitio */
function put(slide) {
  if (travel) return
  const side = spot.up ? 'bottom' : 'top', was = stage.getBoundingClientRect()[side]
  // La parte exterior del chat puede llegar al último píxel del monitor.
  const limit = $('lower').offsetHeight ? 0 : EDGE
  const at = Math.max(EDGE, Math.min(spot.edge, innerHeight - stage.offsetHeight - limit)) + 'px'
  if (stage.style[side] === at) return
  stage.style.top = stage.style.bottom = 'auto'
  stage.style[side] = at
  sliding?.cancel()
  if (slide && !held && !matchMedia('(prefers-reduced-motion:reduce)').matches) {
    const back = was - stage.getBoundingClientRect()[side]
    sliding = stage.animate({ translate: [`0 ${back}px`, '0 0'] }, { duration: 350, easing: 'cubic-bezier(.23,1,.32,1)', fill: 'backwards' })
    sliding.onfinish = shape
  }
  shape()
}

function turn(up, edge) {
  Object.assign(spot, { up, edge })
  cross(() => { stage.classList.toggle('arriba', up); put() })
}

/* Lo que sale de la tarjeta cambia de lado pasando por detrás de ella */
function cross(change) {
  if (stage.classList.contains('travelling')) { change(); return }
  const rail = $('rail'), parts = [$('lower'), ...rail.children, rail], was = parts.map(e => e.getBoundingClientRect())
  change()
  if (document.documentElement.classList.contains('calm')) return
  parts.forEach((e, i) => {
    const is = e.getBoundingClientRect(), x = was[i].x - is.x, y = was[i].y - is.y
    if (was[i].width && Math.hypot(x, y) > 1) e.animate({ translate: [`${x}px ${y}px`, '0 0'] }, { ...Move.spring(.45), ...(e === rail && { pseudoElement: '::after' }) })
  })
}

/* Where the screen ends on each side, in page pixels: the window may go past it */
let screenEdges = [0, Infinity]

/* Conservar el lado en el centro de la pantalla. Solo cambiarlo si el
   borde cortaría la barra y al otro lado sí hay espacio. */
function sides(r) {
  if (r.right == null || travel) return
  screenEdges = [r.left ?? 0, r.right]
  const inset = (innerWidth - preferences.width) / 2
  const gap = r.right - inset - preferences.width
  const room = r.left == null ? Infinity : inset - r.left
  const left = stage.classList.contains('izquierda')
  if (left ? room < BESIDE && gap >= BESIDE : gap < BESIDE && room >= BESIDE) {
    cross(() => stage.classList.toggle('izquierda', !left))
  }
  lean(r.pin)
}

/* When collapsed, the face reaches the right edge too: the window stays where the whole card fits and the face
   does the last stretch inside it. The window says how far it moves away, also while dragging, so that it is
   already in place when released. */
let leaning = 0
const slack = () => stage.classList.contains('closed') && !stage.classList.contains('presenting') ? preferences.width - stage.offsetWidth : 0
function lean(pin) {
  if (!Number.isFinite(pin)) return
  if (travel) { travel.pin = pin; return moveTravel(travel.y) }
  if (leaning === pin) return
  leaning = pin
  stage.style.setProperty('--pin', pin + 'px')
  shape()
}
document.addEventListener('slide', e => {
  stage.classList.toggle('hop', !!e.detail.hop)
  lean(e.detail.pin)
})

async function locate(action = 'where', more) {
  const r = await api('/ui/shell', { action, ...more })
  sides(r)
  shape()
  return r
}

/* Al abrir, la deja donde estaba. La ventana no se enseña hasta que le llega su sitio. */
async function arrive() {
  const { up, edge, fixed } = await locate('where', { reduced: reduced.matches })
  if (typeof fixed === 'boolean' && !pinPosition.disabled) showPin(fixed)
  turn(!!up, edge ?? 0)
}

document.addEventListener('landed', e => {
  if (!shell || travel) return
  sides(e.detail)
  shape()
})

/* La tarjeta viaja como una sola capa. Durante el movimiento no recalculamos
   el diseño ni enviamos un rectángulo de clics por cada muestra del ratón. */
let trip = 0
function beginTravel() {
  trip++
  Flow.stopDust()
  for (const a of docking) a.cancel()
  docking.clear()
  clearTimeout(leaving)
  toward = null
  sliding?.cancel()
  for (const animation of rebounds.values()) animation.cancel()
  rebounds.clear()
  contextMenu(false)
  const top = stage.classList.contains('closed') ? stage.getBoundingClientRect().top : $('tabs').getBoundingClientRect().top
  stage.classList.add('travelling')
  Backdrop.sync()
  travel = { start: top, y: top, pin: leaning }
  measureTravel()
}

function measureTravel() {
  if (!travel) return
  const closed = stage.classList.contains('closed'), tabs = $('tabs')
  travel.origin = stage.offsetTop + (closed ? 0 : tabs.offsetTop)
  travel.height = closed ? stage.offsetHeight : core.offsetTop + core.offsetHeight - tabs.offsetTop
  travel.bottom = Math.max(DOCK, innerHeight - travel.height - DOCK)
  travel.slack = slack()
  moveTravel(travel.y)
}

function moveTravel(top) {
  travel.y = clamp(top, DOCK, travel.bottom)
  const x = Math.min(travel.pin, travel.slack) - Math.min(leaning, travel.slack)
  stage.style.transform = 'translate3d(' + x + 'px,' + (travel.y - travel.origin) + 'px,0)'
}

const docking = new Set()
function unfoldBars() {
  if (reduced.matches || stage.classList.contains('closed')) return
  const left = stage.classList.contains('izquierda')
  for (const [part, offset, scale, delay] of [
    [$('rail'), (left ? 42 : -42) + 'px 0', '.58 .92', 0],
    [$('lower'), '0 ' + (spot.up ? 39 : -39) + 'px', '.94 .62', 40],
  ]) {
    if (part.id === 'lower' && !stage.classList.contains('open')) continue
    const a = part.animate([
      {translate:offset,scale,opacity:0},
      {offset:.64,translate:'0 0',scale:'1.025',opacity:1},
      {translate:'0 0',scale:'1',opacity:1},
    ], {id:'dock-' + part.id, duration:420, delay, fill:'backwards', easing:'cubic-bezier(.22,.62,.34,1)'})
    docking.add(a)
    a.oncancel = a.onfinish = () => { docking.delete(a); shape() }
  }
}

function finishTravel(bounds) {
  const { y, height, pin } = travel, id = trip
  const up = chatAbove(y, innerHeight - height - y, chatSpace())
  travel = null
  lean(pin)
  stage.style.removeProperty('transform')
  turn(up, up ? innerHeight - height - y : y)
  if (bounds) sides(bounds)
  // El arrastre convencional devuelve los límites en la respuesta a settle.
  // Esperar a saber el lado para que no se asome un fotograma por el otro.
  const reveal = () => {
    if (trip !== id || !stage.classList.contains('travelling')) return
    stage.classList.remove('travelling')
    unfoldBars()
    shape()
    hover(stage.matches(':hover'))
  }
  const saved = locate('settle', spot)
  if (bounds) reveal()
  else {
    saved.then(reveal, reveal)
    setTimeout(reveal, 150)
  }
}

function drop() {
  from = null
  if (!held) return
  held = false
  finishTravel()
}

// Las esquinas son para cambiar el tamaño. El espejo solo se activa en franjas
// libres de la tarjeta y nunca en un permiso, un botón o un texto seleccionable.
core.addEventListener('dblclick', e => {
  if (!shell || fixedPosition || pinPosition.disabled || held || push || e.button !== 0 || !e.target.closest('.core') ||
      e.target.closest('button,input,textarea,.rail,.block,.task,.cmd,[role=button]')) return
  const b = core.getBoundingClientRect()
  const dx = Math.min(e.clientX - b.left, b.right - e.clientX)
  const dy = Math.min(e.clientY - b.top, b.bottom - e.clientY)
  if (dx <= 14 && dy >= 24) locate('mirror')
  else if (dy <= 13 && dx >= 24) {
    turn(!spot.up, spot.edge)
    locate('settle', spot)
  }
})

/* La ventana nativa se encarga de la horizontal. Aquí solo llega el desplazamiento
   relativo del gesto, aunque se inicie en otro programa o en otro monitor. */
let push = null
const rebounds = new Map()
function rebound(axis, speed) {
  if (!Number.isFinite(speed) || Math.abs(speed) < .14 || reduced.matches || push[axis]) return
  push[axis] = true
  const kick = -Math.sign(speed) * clamp(Math.abs(speed) * 7, 2, 10)
  const peak = axis === 'x' ? kick + 'px 0' : '0 ' + kick + 'px'
  // Un único rebote hacia dentro. La posición que se guarda sigue siendo la de reposo.
  const animation = stage.animate([
    { translate: '0 0', easing: 'cubic-bezier(.15,.7,.35,1)' },
    { translate: peak, offset: .33, easing: 'cubic-bezier(.35,0,.4,1)' },
    { translate: '0 0' }
  ], { duration: 230, composite: 'add', id: 'impact-' + axis })
  rebounds.set(axis, animation)
  animation.onfinish = () => { rebounds.delete(axis); shape() }
}
document.addEventListener('nudge', e => {
  if (!shell || fixedPosition || held || !Number.isFinite(e.detail?.dy)) return
  const { dy, last, left, right, vx, vy, pin } = e.detail
  if (!push || e.detail.first) {
    push = {}
    beginTravel()
  }
  if (Number.isFinite(pin)) travel.pin = pin
  moveTravel(travel.start + dy)
  const { y, bottom } = travel
  const inset = (innerWidth - preferences.width) / 2 + Math.min(travel.pin, travel.slack), width = preferences.width - travel.slack
  if ((vx < 0 && inset - left <= DOCK + .6) || (vx > 0 && right - inset - width <= DOCK + .6)) rebound('x', vx)
  if ((vy < 0 && y === DOCK) || (vy > 0 && y === bottom)) rebound('y', vy)
  if (last) {
    push = null
    finishTravel(e.detail)
  }
})
reduced.addEventListener('change', () => { if (shell) locate('where', { reduced: reduced.matches }) })

/* Se arrastra por cualquier parte de la tarjeta que no sirva para otra cosa. Hasta que el ratón
   no se mueve un poco sigue siendo un clic. */
let adjusting = null
function corner(e) {
  if (fixedPosition || pinPosition.disabled) return
  if (stage.classList.contains('closed') || !core.contains(e.target) || e.target.closest('button,input,textarea,.rail,.block')) return
  const b = core.getBoundingClientRect()
  const x = e.clientX - b.left, y = e.clientY - b.top
  if (x < 0 || y < 0 || x > b.width || y > b.height || Math.min(x,b.width-x) > 16 || Math.min(y,b.height-y) > 16) return
  const right = x > b.width / 2
  return { sign: right ? 1 : -1, cursor: right === (y > b.height / 2) ? 'nwse-resize' : 'nesw-resize' }
}
stage.addEventListener('pointerdown', e => {
  if (e.button !== 0 || fixedPosition || pinPosition.disabled || pinPosition.contains(e.target)) return
  const handle = corner(e)
  if (handle) {
    adjusting = { ...handle, x: e.screenX, width: preferences.width, id: e.pointerId }
    stage.setPointerCapture(e.pointerId)
    e.preventDefault()
    return
  }
  if (!shell || e.button || e.target.closest('input,textarea,.cmd,.said,#detail')) return
  from = { x: e.screenX, y: e.screenY, client: e.clientY, grab: e.clientX, id: e.pointerId }
  // Si el primer salto ya sale de la tarjeta se perdería el arrastre.
  // Captura en el elemento original para que un clic corto llegue a su botón.
  e.target.setPointerCapture(e.pointerId)
})
stage.addEventListener('pointermove', e => {
  if (adjusting) {
    if (e.pointerId === adjusting.id) resizeCard(adjusting.width + 2 * adjusting.sign * (e.screenX - adjusting.x), false)
    return
  }
  if (!from) core.style.cursor = corner(e)?.cursor ?? ''
  if (!from) return
  if (from.id !== e.pointerId) return
  if (!e.buttons) return drop()
  if (!held) {
    if (Math.hypot(e.screenX - from.x, e.screenY - from.y) < 5) return
    held = true
    push = null
    beginTravel()
    stage.setPointerCapture(e.pointerId)
    window_('drag', { grab: from.grab })
    // El clic que llega al soltar no es un clic
    const stop = c => c.stopPropagation()
    stage.addEventListener('click', stop, { capture: true, once: true })
    addEventListener('pointerup', () => setTimeout(() => stage.removeEventListener('click', stop, true)), { once: true })
  }
  moveTravel(travel.start + e.clientY - from.client)
})
function releasePointer(e) {
  if (e.type === 'lostpointercapture' && stage.hasPointerCapture(e.pointerId)) return
  if (from && from.id !== e.pointerId) return
  if (adjusting && e.pointerId === adjusting.id) {
    const width = e.type === 'pointercancel' ? adjusting.width : preferences.width
    adjusting = null
    resizeCard(width)
    saveView()
  }
  drop()
}
addEventListener('pointerup', releasePointer)
addEventListener('pointercancel', releasePointer)
stage.addEventListener('lostpointercapture', releasePointer)

function fitChat() {
  if (!shell) return
  if (travel) return measureTravel()
  const space = chatSpace()
  if (space) {
    const height = core.offsetTop + core.offsetHeight - $('tabs').offsetTop
    const edge = Math.max(EDGE, spot.edge), free = innerHeight - height - edge
    // Conservar el ancla al crecer el borrador o la sesión. Si el propio
    // cuerpo no cabe, put la aparta temporalmente sin perder su posición.
    if (free >= EDGE && free < space && edge >= space) {
      turn(!spot.up, free)
      locate('settle', spot)
      return
    }
  }
  put(true)
}
const placement = new ResizeObserver(fitChat)
for (const part of [stage, core, $('tabs'), $('lower')]) placement.observe(part)
addEventListener('resize', () => { if (shell) { fitChat(); if (!travel) locate() } })
