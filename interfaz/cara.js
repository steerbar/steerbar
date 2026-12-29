'use strict'
/* Steerbar · la cara
   Los mismos tres guiones son la cara y el dibujo de lo que hace el agente, y se van turnando: entre un dibujo y otro
   siempre vuelve ella. Aquí se decide cuándo sale cada cosa. Las poses están en gestos.js y qué está pasando lo dice
   drawFace, en actividad.js.
   Lleva su propio reloj en vez de las animaciones del navegador: así sabe siempre qué pose se está viendo y, si algo la
   interrumpe a mitad, lo siguiente sale justo de ahí. No mide nada de la tarjeta. */
const FaceMotion = (() => {
  const { LOGO, FACES, DRAWINGS, MOUTHS, OUT, BACK, soft, mixStroke, mixPose, leaving, coming, paint } = Gestures
  const button = document.getElementById('face'), strokes = [...button.querySelectorAll('g path')], root = document.documentElement

  const QUICK = 180                  // lo que tarda en ponerse recta para empezar un gesto
  const LEAST = 900                  // lo que se ve la cara, como poco, antes de un dibujo nuevo
  const AGAIN = 2400                 // y antes de repetir el mismo
  const CUT = 1000                   // lo que se ve un dibujo cuando ya está haciendo otra cosa
  const SLEEP = 5 * 60000            // sin nada que hacer, se duerme

  const BUSY = new Set(['working', 'thinking'])                   // las que se turnan con los dibujos
  const LOOPS = new Set(['idle', 'loading', 'talking', ...BUSY])  // las demás se hacen una vez y se quedan
  const DEAF = new Set(['permission', 'question', 'listening'])   // con estas la boca no es de la voz
  const WINKS = new Set(['idle', 'done', 'plan', ...BUSY])

  /* Con los efectos de Windows apagados está quieta; oculta, ni eso */
  const resting = () => document.hidden || root.classList.contains('calm')

  /* ---------- El reloj ---------- */

  let line = [], began = 0, after    // los tramos que quedan, cuándo ha empezado el primero y qué toca al acabar
  let seen = LOGO                    // la pose que se está viendo
  let lips = null                    // la boca cuando habla, que va aparte del gesto
  let timer, frame, painted = 0

  const rest = (name, pose) => ({ name, ms: Infinity, at: () => pose, until: () => Infinity })
  const pass = (name, to, ms, how, from = seen) => ({ name, ms, at: t => mixPose(from, to, how(t)) })
  const straight = t => soft(t / QUICK)

  function stop() {
    clearTimeout(timer)
    cancelAnimationFrame(frame)
  }
  function play(parts, next) {
    line = parts
    after = next
    began = performance.now()
    if (!talking()) lips = null
    tick()
  }

  function mouth(stroke, now) {
    const t = (now - lips.at) / lips.ms, pose = mixStroke(lips.from, lips.to ?? stroke, soft(t))
    if (t >= 1 && !lips.to) lips = null
    return pose
  }

  function tick() {
    stop()
    const now = performance.now()
    let part = line[0]
    while (!part.loop && now - began >= part.ms) {
      if (line.length === 1) return after()
      began += part.ms
      line.shift()
      part = line[0]
    }
    const t = part.loop ? (now - began) % part.ms : now - began, pose = part.at(t)
    const speaking = lips && now - lips.at < lips.ms
    seen = lips ? [pose[0], pose[1], mouth(pose[2], now)] : pose
    paint(strokes, seen)
    painted = now
    if (button.dataset.expression !== part.name) button.dataset.expression = part.name
    // En las pausas no se despierta hasta que le toque moverse
    const quiet = speaking ? 0 : (part.until?.(t) ?? t) - t
    if (quiet === Infinity) return
    if (quiet > 24) timer = setTimeout(tick, quiet)
    else if (part.slow && !speaking) timer = setTimeout(() => { frame = requestAnimationFrame(tick) }, 24)
    else frame = requestAnimationFrame(again)
  }
  /* En una pantalla muy rápida no hace falta seguirle el ritmo */
  function again() {
    if (performance.now() - painted < 12) frame = requestAnimationFrame(again)
    else tick()
  }

  /* ---------- Los turnos ---------- */

  /* Lo que se quiere ver: la cara, el dibujo que la acompaña, otra cara antes y de quién es */
  let wish = { face: '', drawing: '', first: '', about: [] }
  let mode = ''                      // «face», «drawing», «sign» (el dibujo de lo que te espera o acaba) o «wink»
  let showing = '', drawn = ''       // la cara que se ve y el último dibujo
  let since = 0, arrives = 0, turn   // cuándo empezó lo que se ve, lo que tarda en llegar y el aviso del siguiente cambio
  let idleSince = 0
  let saying = ''

  const talking = () => !!saying && !resting() && mode !== 'sign' && !DEAF.has(wish.face)
  const awake = () => SLEEP - (Date.now() - idleSince)

  function begin(what) {
    clearTimeout(turn)
    mode = what
    since = performance.now()
  }

  /* La cara de ahora, desde lo que se esté viendo. Si era de las que se quedan, ya ha hecho su gesto. */
  function showFace() {
    begin('face')
    if (wish.face === 'idle' && !saying && awake() <= 0) return doze()
    showing = talking() && !BUSY.has(wish.face) ? 'talking' : wish.face
    if (talking()) lips ??= { from: seen[2], to: MOUTHS[saying], at: since, ms: QUICK }
    const face = FACES[showing], loop = LOOPS.has(showing), to = loop ? LOGO : face.still
    arrives = seen === to ? 0 : BACK
    play([pass(showing, to, arrives, coming), loop ? { ...face, name: showing, loop } : rest(showing, to)])
    turns()
  }

  function draw() {
    begin('drawing')
    drawn = wish.drawing
    const drawing = DRAWINGS[drawn]
    play([pass(drawn, drawing.at(0), OUT, leaving), { ...drawing, name: drawn, slow: true }], showFace)
  }

  /* Mira si toca cambiar y, si aún no, cuándo */
  function turns() {
    if (mode !== 'face' && mode !== 'drawing') return
    clearTimeout(turn)
    const spent = performance.now() - since, at = (ms, what) => { turn = setTimeout(what, Math.max(0, ms - spent)) }
    if (mode === 'drawing') { if (wish.drawing !== drawn) at(OUT + CUT, showFace) }
    else if (talking()) return
    else if (wish.face === 'idle') turn = setTimeout(showFace, Math.max(0, awake()))
    else if (!BUSY.has(wish.face)) return
    else if (!wish.drawing) { if (showing !== wish.face) showFace() }
    // El mismo dibujo espera a que la cara acabe su gesto
    else at(arrives + (wish.drawing === drawn ? Math.max(AGAIN, FACES[showing].ms) : LEAST), draw)
  }

  /* Lo que te espera o lo que acaba no hace cola: su dibujo una vez y luego la cara, que se queda */
  function start() {
    drawn = ''
    if (LOOPS.has(wish.face)) return showFace()
    begin('sign')
    const parts = []
    if (wish.first) parts.push(pass(wish.first, LOGO, QUICK, straight), { ...FACES[wish.first], name: wish.first })
    if (wish.drawing) {
      const drawing = DRAWINGS[wish.drawing]
      parts.push(pass(wish.drawing, drawing.at(0), OUT, leaving, wish.first ? LOGO : seen), { ...drawing, name: wish.drawing })
    }
    if (parts.length) play(parts, stay)
    else stay()
  }
  function stay() {
    begin('face')
    if (talking()) return showFace()
    showing = wish.face
    const face = FACES[showing], straighten = seen === LOGO ? 0 : QUICK
    play([wish.drawing ? pass(showing, LOGO, BACK, coming) : pass(showing, LOGO, straighten, straight), { ...face, name: showing }, rest(showing, face.at(face.ms))])
  }

  /* Dormida se queda quieta. Si ya lo estaba mientras no se veía la ventana, no hace falta verla cerrar los ojos. */
  function doze() {
    showing = 'asleep'
    const { ms, at } = FACES.asleep, late = awake() < -1000
    play([...(late ? [] : [pass(showing, LOGO, QUICK, straight), { ...FACES.asleep, name: showing }]), rest(showing, at(ms))])
  }
  function wake() {
    if (wish.face !== 'idle') return
    const asleep = showing === 'asleep'
    idleSince = Date.now()
    if (resting()) settle()
    else if (asleep) showFace()
    else turns()
  }

  /* Quieta, en la pose que mejor cuenta lo que pasa */
  function settle() {
    stop()
    clearTimeout(turn)
    if (document.hidden) return
    lips = null
    showing = wish.face === 'idle' && awake() <= 0 ? 'asleep' : wish.face
    line = [rest(showing, FACES[showing].still)]
    tick()
    if (showing === 'idle') turn = setTimeout(settle, awake())
  }
  const restart = () => { if (wish.face) resting() ? settle() : start() }

  /* ---------- Lo que la mueve ---------- */

  function show(face, { drawing = '', first = '', about = [] } = {}) {
    const was = wish, news = about.some(id => !was.about.includes(id))
    if (face === 'idle' && was.face !== 'idle') idleSince = Date.now()
    wish = { face, drawing, first, about }
    // De las que se quedan solo se repite el gesto si es por otra cosa: otro permiso, otra respuesta
    if (face === was.face && drawing === was.drawing && (LOOPS.has(face) || !news)) return
    if (!resting() && BUSY.has(face) && BUSY.has(was.face)) turns()
    else restart()
  }

  /* Al leer en voz alta la boca va por libre: el núcleo dice qué forma toca y los ojos siguen a lo suyo. Los dibujos
     esperan, porque la taparían. Si algo te espera, manda su cara. */
  function speak(shape = '') {
    const was = talking()
    saying = Object.hasOwn(MOUTHS, shape) ? shape : ''
    const now = talking()
    if (!was && !now) return
    if (!now) idleSince = Date.now()
    lips = { from: seen[2], to: now ? MOUTHS[saying] : null, at: performance.now(), ms: was && now ? 70 : QUICK }
    // Si trabaja o piensa, los ojos ya están en lo suyo
    if (was !== now && mode !== 'wink') {
      if (mode !== 'face' || !BUSY.has(wish.face) || showing !== wish.face) return showFace()
      begin('face')
      turns()
    }
    tick()
  }

  /* El guiño sale al momento. Mientras hace una señal no se la corta. */
  button.addEventListener('pointerenter', () => {
    if (resting() || mode === 'sign' || !WINKS.has(wish.face)) return
    idleSince = Date.now()
    begin('wink')
    showing = 'hover'
    play([pass(showing, LOGO, seen === LOGO ? 0 : QUICK, straight), { ...FACES.hover, name: showing }], showFace)
  })
  document.getElementById('stage').addEventListener('pointerenter', wake)
  document.addEventListener('visibilitychange', restart)
  let calm = root.classList.contains('calm')
  new MutationObserver(() => { if (calm !== (calm = root.classList.contains('calm'))) restart() }).observe(root, { attributes: true, attributeFilter: ['class'] })

  return { show, speak }
})()
