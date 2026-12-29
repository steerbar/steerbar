'use strict'

/* Efectos breves del HUD. El contenido siempre se actualiza primero.
   Las capas de salida son decorativas y nunca reciben el puntero. */
const Flow = (() => {
  const reduced = matchMedia('(prefers-reduced-motion: reduce)')
  const calm = () => document.hidden || reduced.matches || document.documentElement.classList.contains('calm')
  const clamp = x => Math.max(0, Math.min(1, x))
  const smooth = x => x * x * (3 - 2 * x)
  const out = 'cubic-bezier(.2,.8,.2,1)'
  const box = e => e.getBoundingClientRect()
  const items = rail => [...rail.querySelectorAll('#face, #apps > button, #usage, #settings, #hide')]
  const active = new Set()
  function play(el, keyframes, timing, id, done) {
    const a = el.animate(keyframes, { ...timing, id })
    active.add(a)
    a.oncancel = a.onfinish = () => { active.delete(a); done?.() }
    return a
  }

  /* El gradiente está pintado en una sola capa. La franja va del pie
     a la cabecera sin mover el contenido ni cubrir el borde luminoso. */
  let lastSession, lastTone, visible = false, wash, pending = 0, lastWash = -Infinity
  function stopWash() {
    clearTimeout(pending)
    pending = 0
    if (wash) {
      wash.getAnimations({subtree:true}).forEach(a => a.cancel())
      wash.remove()
      wash = null
    }
  }
  function status(core, session, tone, enabled) {
    const same = session === lastSession && visible && enabled
    const changed = tone !== lastTone
    lastSession = session
    lastTone = tone
    visible = enabled
    if (!same || !session || !tone || calm()) { stopWash(); return }
    if (!changed) return
    clearTimeout(pending)
    // Agrupar las alternancias rápidas entre escritura y herramientas.
    const soft = tone === 'go' || tone === 'talk'
    const delay = soft ? Math.max(65, lastWash + 1050 - performance.now()) : 0
    const reveal = () => {
      stopWash()
      if (calm() || !core.isConnected) return
      lastWash = performance.now()
      const layer = document.createElement('div')
      layer.className = 'state-bloom'
      layer.dataset.tone = tone
      layer.ariaHidden = 'true'
      const ribbon = document.createElement('i')
      layer.append(ribbon)
      core.querySelector('.paper').after(layer)
      wash = layer
      play(ribbon, [
        {transform:'translate(2%,68%) scale(.98,.88) rotate(-3deg)',opacity:0},
        {offset:.18,transform:'translate(-1%,46%) scale(1,1) rotate(-2deg)',opacity:.9},
        {offset:.52,transform:'translate(1%,-3%) scale(1.04,1.08) rotate(1deg)',opacity:1},
        {offset:.82,transform:'translate(-1%,-46%) scale(1.02,1) rotate(-1deg)',opacity:.85},
        {transform:'translate(1%,-70%) scale(.98,.87) rotate(-3deg)',opacity:0},
      ], {duration:soft ? 980 : 1100, fill:'backwards'}, 'state-wash', () => {
        layer.remove()
        if (layer === wash) wash = null
      })
    }
    if (delay) pending = setTimeout(reveal,delay)
    else reveal()
  }

  /* Al abrir, las posiciones finales de los botones ya son las que reciben
     los clics. Solo se mueven sus dibujos y el fondo de la barra. */
  let previousActive = null
  const folds = new Set()
  function cancelFold() {
    for (const a of folds) a.cancel()
    folds.clear()
  }
  function fold(el, frames, options, name, done) {
    const a = play(el, frames, { easing:out, ...options }, 'fold-' + name, () => { folds.delete(a); done?.() })
    folds.add(a)
  }
  const center = (r, parent, up) => up ? parent.bottom - r.bottom + r.height / 2 : r.top - parent.top + r.height / 2
  function beforeRail(stage, open, current) {
    const old = previousActive
    previousActive = current
    const toggled = open !== stage.classList.contains('open')
    if (!toggled && old === current) return
    const rail = stage.querySelector('#rail')
    if (calm()) { cancelFold(); return }
    const up = stage.classList.contains('arriba')
    const bounds = box(rail)
    const heights = new Map()
    for (const button of items(rail)) {
      const r = box(button)
      if (r.height) heights.set(button,center(r,bounds,up))
    }
    const height = parseFloat(getComputedStyle(rail,'::after').height) || bounds.height
    cancelFold()
    for (const gone of rail.querySelectorAll('.fold-out')) gone.remove()
    return { rail, up, open, current, old, toggled, height, heights }
  }
  function afterRail(before) {
    if (!before || calm()) return
    const { rail, up, open, current, old, toggled, height, heights } = before
    const bounds = box(rail), dir = up ? -1 : 1
    if (!bounds.height || !height) return
    const duration = open ? 315 : 235
    if (toggled && Math.abs(height - bounds.height) > 1) {
      fold(rail, { height: [height+'px',bounds.height+'px'] }, {duration,pseudoElement:'::after'}, 'surface')
    }
    const buttons = items(rail).map(button => [button,box(button)])
    let n = 0
    for (const [button, r] of buttons) {
      const was = heights.get(button)
      if (!r.height) {
        if (was && toggled && !open) {
          const svg = button.querySelector('svg')
          if (!svg) continue
          const ghost = svg.cloneNode(true)
          ghost.classList.add('fold-out')
          ghost.ariaHidden = 'true'
          for (const node of ghost.querySelectorAll('[id]')) node.removeAttribute('id')
          ghost.style[up ? 'bottom' : 'top'] = (was - 9)+'px'
          rail.append(ghost)
          fold(ghost, { opacity:[.85,0], transform:['none','translateY('+(-dir*26)+'px) scale(.66)'] },
            {duration:135}, 'out', () => ghost.remove())
        }
        continue
      }
      const y = center(r,bounds,up)
      if (button === current && old && old !== current && heights.has(old) && !toggled && open) {
        const d = (heights.get(old) - y)*dir
        fold(current, {transform:['translateY('+d+'px)','none']}, {duration:240,pseudoElement:'::before'}, 'selection')
      }
      if (!toggled) continue
      const d = was ? (was-y)*dir : -dir*Math.min(42,y*.38)
      const delay = was ? 0 : Math.min(94, n++ * 19)
      if (button.id === 'face') {
        const face = button.querySelector('svg')
        if (rail.closest('.closed')) fold(face,{scale:[open ? 1.56 : .62,1]}, {duration},'anchor')
        continue
      }
      if (Math.abs(d)<1 && was) continue
      const nodes = button.querySelectorAll(':scope > svg,:scope > span')
      for (const icon of nodes) {
        fold(icon, [
          {translate:'0 '+d+'px',opacity:was ? 1 : 0,scale:was ? 1 : .72},
          {offset:.77,translate:'0 '+(-Math.sign(d)*1.3)+'px',opacity:1,scale:1.02},
          {translate:'0 0',opacity:1,scale:1},
        ], {duration:duration-28,delay,fill:'backwards',easing:'cubic-bezier(.2,.62,.35,1)'}, 'item')
      }
    }
  }

  const TINT = 360, WIPE = 275      // the tab being closed: it lights up and is wiped away
  const dusting = new Set()         // when several are closed in a row, more than one is dissolving
  const stopDust = () => { for (const end of [...dusting]) end() }
  /* `wait`: how long the card takes to reach its size. Until then the tab stays whole, attached to it. Returns
     how long until its place is free. */
  function dust(ghost, target, air, wait = 0) {
    if (calm() || !target) return false
    const accent = getComputedStyle(target).getPropertyValue('--coral').trim()
    const visibleTarget = () => !calm() && target.classList.contains('on') && air.isConnected && !air.closest('.closed')
    let tint, stopScatter
    const end = () => {
      if (!dusting.delete(end)) return
      clearTimeout(safety)
      clearTimeout(waiting)
      tint?.cancel()
      stopScatter?.()
      ghost.remove()
    }
    // El lienzo nace después de que se haya visto la pestaña entera en ambos colores.
    const begin = () => {
      if (!visibleTarget()) return end()
      ghost.classList.add('tab-tint')
      tint = play(ghost, [
        {backgroundColor:accent},
        {offset:.46,backgroundColor:accent},
        {offset:.66,backgroundColor:'#fff'},
        {backgroundColor:'#fff'},
      ], {duration:TINT,fill:'backwards'}, 'dust-tint', () => {
        if (tint.playState !== 'finished' || !visibleTarget()) return end()
        stopScatter = scatter(ghost, target, air, accent, visibleTarget, end)
        if (!stopScatter) end()
      })
    }
    const safety = setTimeout(end,1350+wait), waiting = wait ? setTimeout(begin,wait) : 0
    dusting.add(end)
    if (!wait) begin()
    return wait + TINT + WIPE
  }

  /* Un solo lienzo por ráfaga. Los puntos nacen en la superficie de la
     pestaña, se estrechan en una curva y terminan en el icono del proveedor. */
  function scatter(ghost, target, air, accent, visibleTarget, done) {
    const icon = target.querySelector('svg')
    const from = box(ghost), to = box(icon ?? target), origin = box(air)
    if (!from.width || !to.width) return
    const canvas = document.createElement('canvas'), ctx = canvas.getContext('2d')
    if (!ctx) return
    const right = to.left > from.left
    const x0 = Math.min(from.left,to.left)-12, y0 = Math.min(from.top,to.top)-8
    const width = Math.ceil(Math.max(from.right,to.right)-x0+16)
    const height = Math.ceil(Math.max(from.bottom,to.bottom)-y0+20)
    const dpr = Math.min(2,devicePixelRatio || 1)
    canvas.width = Math.ceil(width*dpr)
    canvas.height = Math.ceil(height*dpr)
    canvas.className = 'tab-dust'
    canvas.dataset.target = target.id
    canvas.ariaHidden = 'true'
    Object.assign(canvas.style,{left:(x0-origin.left)+'px',top:(y0-origin.top)+'px',width:width+'px',height:height+'px'})
    ctx.scale(dpr,dpr)
    const fx = from.left-x0, fy = from.top-y0, tx = to.left-x0+to.width/2, ty = to.top-y0+to.height/2
    const sx = fx + from.width*.5, sy = fy + from.height*.5
    const dx = tx-sx, dy = ty-sy
    const colors = ['#fff','#ffd1e9','#d1b3ff','#a2ccff','#aff6e9','#ffe0c5',accent]
    const count = Math.round(Math.max(670,Math.min(1260,from.width*8.6)))
    const grains = []
    const rand = Math.random
    for (let i=0;i<count;i++) {
      const u=rand(), v=rand(), angle=rand()*6.283, radius=Math.sqrt(rand())*8
      grains.push({
        x:(u-.5)*(from.width-5), y:(v-.5)*(from.height-4),
        lag:(right ? 1-u : u)*.235 + rand()*.105, span:.51+rand()*.14,
        jitter:(rand()+rand()-1)*(i%11 ? 20 : 39), roll:rand()*6.283,
        hx:radius*Math.cos(angle), hy:radius*Math.sin(angle),
        size:.62+rand()**2*1.03, ink:.42+rand()*.58, hue:i%colors.length,
      })
    }
    let frame = 0, arrival
    const dir = right ? 'to right' : 'to left'
    ghost.style.maskImage = 'linear-gradient('+dir+',#000 38%,transparent 56%)'
    ghost.style.maskSize = '270% 100%'
    const start = right ? '0% 0' : '100% 0', finish = right ? '100% 0' : '0% 0'
    const wipe = play(ghost, {maskPosition:[start,finish],opacity:[1,.88,0]}, {duration:WIPE,easing:'ease-in',fill:'both'}, 'dust-wipe', () => ghost.remove())
    air.append(canvas)
    const began = performance.now()
    const duration = 780
    let last = -Infinity
    function paint(now) {
      if (!visibleTarget() || !canvas.isConnected || now-began >= duration) return done()
      frame = requestAnimationFrame(paint)
      if (now-last < 14) return
      last = now
      ctx.clearRect(0,0,width,height)
      const phase = (now-began)/duration
      for (const p of grains) {
        const t = (phase-p.lag)/p.span
        if (t<=0 || t>=1) continue
        const progress = smooth(t)
        const loose = (1-progress)**3, tight = progress**4
        const bend = 4*progress*(1-progress)
        const spread = bend*p.jitter
        const x = sx + dx*(progress + bend*(.5-progress)*.77) + p.x*loose + p.hx*tight + spread*.56
        const y = sy + dy*(progress + bend*.08) + p.y*loose + p.hy*tight + spread
        const light = .81 + .19*Math.sin(t*12+p.roll)
        const size = p.size*light
        ctx.globalAlpha = p.ink*clamp(t*9)*clamp((1-t)*6)
        ctx.fillStyle = colors[(p.hue + Math.floor(progress*2))%colors.length]
        ctx.fillRect(x,y,size,size)
      }
      if (!arrival && phase > .62 && icon) {
        arrival = play(icon, [
          {scale:1,filter:'brightness(1)'},
          {scale:1.16,filter:'brightness(1.7)'},
          {scale:1,filter:'brightness(1)'},
        ], {duration:265,easing:'ease-out'},'dust-arrival')
      }
    }
    frame = requestAnimationFrame(paint)
    return () => {
      cancelAnimationFrame(frame)
      wipe.cancel()
      arrival?.cancel()
      canvas.remove()
    }
  }

  function cancel() {
    visible = false
    stopWash()
    stopDust()
    for (const a of active) a.cancel()
    active.clear()
    folds.clear()
  }
  reduced.addEventListener('change',cancel)
  document.addEventListener('visibilitychange',cancel)
  return { beforeRail, afterRail, status, dust, stopDust, cancel }
})()
