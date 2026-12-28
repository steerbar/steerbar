'use strict'
/* Steerbar · la cara. Una prueba compara sus cápsulas y sus curvas con las del editor de expresiones.
   Calculamos una vez las poses de cada gesto para animar la cara sin
   medir la tarjeta en cada fotograma. */
const FaceMotion = (() => {
  const button = document.getElementById('face')
  const parts = [...button.querySelectorAll('g rect')]
  const reduced = matchMedia('(prefers-reduced-motion: reduce)')
  const base = [[21,18.5],[79,18.5],[63,42.5]]
  const gestures = {
    idle:       { ms: 3650, lag: 0 },
    loading:    { ms: 1550, lag: 60 },
    working:    { ms: 1950, lag: 30 },
    thinking:   { ms: 2400, lag: 45 },
    permission: { ms: 1900, lag: 10 },
    question:   { ms: 2250, lag: 35 },
    done:       { ms: 1500, lag: 35 },
    error:      { ms: 1450, lag: 5 },
    ready:      { ms: 2650, lag: 45 },
    hover:      { ms: 900, lag: 20 },
  }
  const clamp = (x,lo,hi) => Math.min(hi,Math.max(x,lo))
  const round = x => +x.toFixed(3)
  const pos=(n,t)=>clamp((n-t[0])/(t[1]-t[0]),0,1)
  function ease(t){return t*t*(3-2*t)}
  function pulse(t,a,b,c,d){return ease(pos(t,[a,b]))-ease(pos(t,[c,d]))}
  function shape(k,phase,j){
   const g=gestures[k], a=1, eye=j<2, r=j===1, m=j===2
   const lag=g.lag/g.ms
   const t=clamp((phase-j*lag)/(1-2*lag),0,1)
   const p=(...args)=>pulse(t,...args)
   let x=0,y=0,h=1,w=1
   switch(k){
   case 'idle':
    if(eye)h-=.72*p(.43,.456,.47,.506)
    else y=.7*p(.43,.47,.51,.58)
    break
   case 'loading':{
    const open=p(.10,.24,.25,.38)
    y=-4.5*open;h-=.62*p(.02,.09,.11,.21);h+=.06*open
    break}
   case 'working':
    x=(eye?4.7:2.4)*(p(.07,.22,.38,.53)-p(.53,.65,.79,.92))
    if(eye)h-=.19*p(.03,.16,.82,.96)
    break
   case 'thinking':
    y=(eye?-4.6:-1.6)*p(.08,.27,.68,.85)
    x=(eye?-3.2:-2)*p(.14,.29,.51,.68)+(eye?2:1.6)*p(.55,.65,.73,.85)
    if(eye)h-=.52*p(.72,.76,.78,.825)
    break
   case 'permission':{
    const q=p(.08,.16,.18,.27)+.76*p(.3,.38,.40,.52)
    y=(eye?-4:1)*q
    if(m)w-=.13*q
    else h+=.09*q
    break}
   case 'question':{
    const lift=p(.10,.27,.64,.84)
    y=(r?-6:j===0?1.1:0)*lift;x=(m?-4:1)*lift
    if(j===0)h-=.14*lift
    break}
   case 'done':
    y=2*p(.05,.13,.14,.21)-6.7*p(.15,.31,.33,.50)+1.5*p(.43,.52,.535,.64)
    if(eye)h-=.38*p(.04,.13,.14,.23)+.15*p(.42,.52,.54,.67)
    if(m)w+=.09*p(.24,.34,.49,.62)
    break
   case 'error':
    x=4.2*(p(.06,.12,.125,.20)-p(.14,.21,.23,.30)+.64*p(.24,.31,.32,.40)-.3*p(.33,.41,.42,.49))
    if(eye)h-=.31*p(.04,.12,.36,.52)
    break
   case 'ready':
    x=(eye?5:3.3)*p(.12,.27,.61,.8)
    y=(eye?-1.5:.4)*p(.12,.27,.61,.8)
    if(r)h-=.62*p(.36,.405,.42,.47)
    break
   case 'hover':
    if(r)h-=.82*p(.12,.25,.32,.51)
    else y=-1.85*p(.12,.31,.33,.55)
    break
   }
   const width=34*(1+(w-1)*a),height=17*Math.max(.15,1+(h-1)*a)
   return [base[j][0]+x*a-width/2,base[j][1]+y*a-height/2,width,height,height/2].map(round)
  }

  const loops = new Set(['idle','loading','working','thinking'])
  const cache = new Map()
  function frames(name) {
    if (cache.has(name)) return cache.get(name)
    const { ms } = gestures[name]
    const n = Math.ceil(ms * .06)
    // Los bucles activos muestran una de cada dos poses. El guiño es breve.
    const stride = name === 'idle' ? 1 : 2
    const changes = new Set([0])
    const tracks = parts.map((_,j) => {
      const poses = Array.from({length:n+1}, (_,i) => shape(name, i/n, j).map(v => v+'px'))
      if (loops.has(name)) {
        for (let i = stride; i < n; i += stride) {
          if (poses[i].some((v,k) => v !== poses[i-stride][k])) changes.add(i)
        }
      }
      return poses.flatMap(([x,y,width,height,rx],i) => {
        // Durante las pausas solo necesitamos los extremos.
        if (i && i<n && poses[i].every((v,k) => v===poses[i-1][k] && v===poses[i+1][k])) return []
        return [{ offset:i/n, x, y, width, height, rx, ry:rx }]
      })
    })
    const motion = { tracks, times: [...changes].sort((a,b) => a-b).map(i => ms*i/n) }
    cache.set(name, motion)
    return motion
  }

  let state = '', running = [], timer
  function runLoop(ms, times) {
    for (const animation of running) {
      animation.pause()
      animation.currentTime = 0
    }
    if (times.length < 2) return
    const started = performance.now()
    let last = 0
    function tick() {
      // Si el hilo se ocupa, se muestra la pose que toca sin acumular retraso.
      const phase = (performance.now() - started) % ms
      const next = times.findIndex(time => time > phase)
      const time = times[next === -1 ? times.length - 1 : next - 1]
      if (time !== last) {
        for (const animation of running) animation.currentTime = time
        last = time
      }
      // Todos los bucles vuelven a la pose de partida antes de acabar.
      const wake = next === -1 ? ms + times[1] : times[next]
      timer = setTimeout(tick, Math.ceil(wake - phase))
    }
    tick()
  }

  function play(name) {
    clearTimeout(timer)
    for (const animation of running) {
      animation.onfinish = null
      animation.cancel()
    }
    running = []
    button.dataset.expression = name
    if (!name || reduced.matches || document.hidden) return
    const { tracks, times } = frames(name)
    const duration = gestures[name].ms
    const loop = loops.has(name)
    const iterations = loop ? Infinity : name === 'permission' ? 2 : 1
    running = parts.map((part,j) => part.animate(tracks[j], {duration, iterations}))
    if (loop) runLoop(duration, times)
    if (name === 'hover') running[0].onfinish = () => {
      if (loops.has(state)) play(state)
      else button.dataset.expression = state
    }
  }
  button.addEventListener('pointerenter', () => {
    if (state && !['permission','question','error','loading'].includes(state)) play('hover')
  })
  reduced.addEventListener('change', () => play(state))
  document.addEventListener('visibilitychange', () => play(state))
  return {
    show(name) {
      if (state === name) return
      state = Object.hasOwn(gestures,name) ? name : 'idle'
      play(state)
    },
  }
})()
