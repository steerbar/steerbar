'use strict'
/* Steerbar · página de muestra
   Solo al abrir index.html suelto. Imita al núcleo con datos de mentira: entra por receive() y
   sale por api() y download(), igual que los de verdad. La app no lo lleva. */

if (!key) {
  const now = () => Date.now(), pause = ms => new Promise(r => setTimeout(r, ms))
  let n = 0, run = 0, fail = false, voiced = 'missing'

  /* ---------- Datos de mentira ---------- */

  /* Un paisaje de juego dibujado, para las capturas y para el fondo de la ventana */
  function scene(k, width = 640, height = 400) {
    const [sky, sun, far, near, coat] = [['#8fd3ff', '#fff3b0', '#3f7d5a', '#2b5c43', '#ffad83'], ['#ffb27d', '#fff0d0', '#8a4b6b', '#5e2f52', '#69bfff'], ['#39408c', '#e9ecff', '#5566b8', '#252c66', '#a4ff70'], ['#d8e9e4', '#ffffff', '#7fa79c', '#47685f', '#ff9bb5']][k % 4]
    return 'data:image/svg+xml,' + encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 64 40" preserveAspectRatio="xMidYMid slice"><path fill="${sky}" d="M-40-80H104V80H-40z"/><circle cx="${46 - k * 5}" cy="9" r="4.6" fill="${sun}"/><path fill="${far}" d="M-40 28Q14 13 33 26T104 21V120H-40z"/><path fill="${near}" d="M-40 34Q22 25 104 33V120H-40z"/><rect x="${20 + k * 4}" y="17" width="9" height="14" rx="4.5" fill="${coat}"/><path d="M${23 + k * 4} 22v1.6M${26 + k * 4} 22v1.6" stroke="#1b0a04" stroke-width="1.3" stroke-linecap="round"/></svg>`)
  }
  download = async id => scene(+id.split('-').at(-1))
  const shot = k => ({ id: `foto${++n}-${k}`, tool: 'Read', at: now() })

  const POINTS = ['Sacar dos fotos: general y de cerca', 'Preparar tablero de materiales', 'Verlo en el juego y hacer las fotos', 'Explicar cada mapa con fotos', 'Montar un sitio fijo de pruebas', 'Dejarlo todo apuntado', 'Revisar las gafas en primera persona', 'Medir la rueda de colores', 'Quitar los brillos del cristal', 'Probar con la prenda de referencia', 'Pasarlo al juego', 'Escribir las notas']
  const plan = (count, done) => POINTS.slice(0, count).map((subject, i) => ({ id: String(i + 1), subject, status: i < done ? 'completed' : i === done ? 'in_progress' : 'pending' }))
  const tool = (id, name, input, status = 'ok', ms = 400) => ({ id, name, input, agent: '', turn: 'a', at: now() - 5000 - ms, end: status === 'running' ? 0 : now() - 5000, status })
  const PHOTOS = tool('fotos', 'Bash', { command: 'python fotos.py', description: 'Fotografía los otros cinco tableros' }, 'running')
  const STEPS = () => [tool('p1', 'Read', { file_path: 'D:\\juego\\jugador.js' }), tool('p2', 'Grep', { pattern: 'gravedad' }), tool('p3', 'Edit', { file_path: 'D:\\juego\\jugador.js' }), tool('p4', 'Bash', { command: 'npm test', description: 'Pasa las pruebas' }, 'ok', 14200), tool('p5', 'Edit', { file_path: 'D:\\juego\\camara.js' }, 'running')]
  const FINAL = 'El salto ya sube **un 20 % más** y las pruebas pasan.\n\nHe tocado dos archivos:\n\n- `jugador.js`: la fuerza del salto pasa de 9 a 10,8.\n- `camara.js`: la cámara espera 80 ms antes de seguirte, para que se note el impulso.\n\n```js\nconst SALTO = 10.8\nconst ESPERA = 80\n```\n\nSi te parece demasiado, baja `SALTO` a 10. No he cambiado la gravedad, porque también la usan las cajas.'
  const limitsAt = p => [{ kind: 'five_hour', percentUsed: p, resetsAt: new Date(now() + 7.2e6).toISOString() }, { kind: 'seven_day', percentUsed: 31, resetsAt: new Date(now() + 4e8).toISOString() }]
  const helper = (id, name, at, does) => ({ id, name, type: 'Explore', parent: '', at: now() - at, end: 0, status: 'running', tool: does })
  const HELPERS = () => [helper('s1', 'Busca referencias de gafas', 130e3, { name: 'WebSearch', input: { query: 'gafas aviador' } }), helper('s2', 'Revisa los mapas de textura', 48e3, { name: 'Read', input: { file_path: 'D:\\ropa\\normal.png' } })]
  /* Un ritmo inventado, con la misma forma que el de verdad */
  const pace = phase => ({
    pace: { tokens: 12480, phase, at: now(), spent: { wait: 21000, think: 96000, write: 143000, tool: 58000, you: 12000 }, steps: Array.from({ length: 8 }, (_, j) => ({ at: now() - (8 - j) * 6000, ms: 5200 + j * 300, wait: 700, think: j % 3 ? 0 : 1800, chars: 900 + j * 60, tokens: 300 + j * 20 })) },
    pens: [{ id: 'p', chars: 0, think: 0, since: 0 }],
  })
  setInterval(() => { for (const s of sessions.values()) if (s.status === 'busy' && s.pens?.length) s.pens[0].chars += Math.max(0, Math.sin(now() / 4000) + 1.2) * 70 }, 250)

  const SESSION = {
    taller: () => ({ app: 'claude', project: 'Vestuario', cwd: 'D:\\Vestuario', name: 'Vestuario: gafas, rueda y prueba en el juego', status: 'busy', waitingFor: '', turn: { id: 'a', at: now() - 6950e3, end: 0, reason: '' }, tasks: plan(6, 2), tools: [PHOTOS], agents: HELPERS(), images: [shot(0), shot(1)], context: { percent: 61 }, limits: limitsAt(64), final: { text: FINAL }, ...pace('tool') }),
    juego: () => ({ ...SESSION.taller(), project: 'mi-juego', cwd: 'D:\\juego', name: 'Subir el salto del jugador', turn: { id: 'a', at: now() - 1448e3, end: 0, reason: '' }, tasks: [], tools: STEPS(), agents: [], images: [], context: { percent: 38 } }),
    tienda: () => ({ ...SESSION.juego(), project: 'tienda', cwd: 'D:\\tienda', name: 'Página de la tienda', status: 'idle', turn: { id: 'a', at: now() - 900e3, end: now() - 60e3, reason: 'answer' }, tools: STEPS().slice(0, 4) }),
    notas: () => ({ ...SESSION.tienda(), project: 'notas', cwd: 'D:\\notas', name: 'Ordenar las notas de clase' }),
    musica: () => ({ ...SESSION.tienda(), project: 'musica', cwd: 'D:\\musica', name: 'Lista de canciones' }),
    viaje: () => ({ ...SESSION.tienda(), project: 'viaje', cwd: 'D:\\viaje', name: 'Viaje a Lisboa' }),
    fotos: () => ({ ...SESSION.tienda(), project: 'fotos', cwd: 'D:\\fotos', name: 'Renombrar las fotos' }),
    'ventana-1': () => ({ ...SESSION.tienda(), app: 'chatgpt', project: '', cwd: '', name: 'Un cuento con un faro', model: 'Instant', tools: [], limits: [], final: { text: 'Hasta que una noche se encendió.' } }),
    codex: () => ({ ...SESSION.juego(), app: 'chatgpt', name: 'Arreglar el menú', limits: limitsAt(22) }),
    hermes: () => ({ ...SESSION.taller(), app: 'hermes', project: 'Perfil casa', cwd: '', name: 'Resumen de la semana', turn: { id: 'a', at: now() - 312e3, end: 0, reason: '' }, tasks: ['Leer los correos', 'Apuntar lo pendiente', 'Escribir el resumen', 'Dejarlo en el escritorio'].map((subject, i) => ({ id: String(i), subject, status: i < 1 ? 'completed' : i === 1 ? 'in_progress' : 'pending' })), tools: [tool('h1', 'Read', { file_path: 'notas/lunes.md' }), tool('h2', 'Paso', { description: 'Mirando el calendario' }, 'running')], agents: [], images: [], limits: [] }),
    pi: () => ({ ...SESSION.juego(), app: 'pi', project: 'tienda', cwd: 'D:\\tienda', name: 'Ordenar el catálogo', limits: [], agents: [] }),
  }
  const BUILD = [{ toolName: 'Bash', ruleContent: 'npm run build:*' }]
  const LONG = 'cd "D:/Vestuario" && npm run build -- --modo produccion --salida dist/ropa \\\n  && node scripts/empaqueta.mjs --entrada dist/ropa --texturas 2048 --formato webp \\\n  && for t in gafas rueda chaqueta pantalon; do\n       node scripts/foto.mjs --prenda "$t" --luz estudio --salida "capturas/$t.png"\n     done \\\n  && node scripts/compara.mjs capturas referencia --umbral 0.02 > informe.txt \\\n  && git add dist/ropa capturas informe.txt \\\n  && git commit -m "Tableros nuevos: gafas, rueda, chaqueta y pantalón"'
  const JUMP = { question: '¿Qué salto prefieres?', header: 'Salto', options: [{ label: 'Más alto', description: 'Sube un 20 % y tarda lo mismo en caer' }, { label: 'Más largo', description: 'La misma altura, pero llegas más lejos' }] }
  const LAND = { question: '¿Y al caer?', header: 'Caída', options: [{ label: 'Levanta polvo' }, { label: 'Tiembla la cámara' }, { label: 'Sin efecto' }] }
  const READY = { question: '¿Qué dejo listo para mañana?', header: 'Mañana', multiSelect: true, options: [{ label: 'Las fotos de los tableros' }, { label: 'La rueda de colores' }, { label: 'Las notas' }, { label: 'La copia de seguridad', description: 'Tarda unos diez minutos' }] }

  const BOTH = { taller: {}, juego: {}, 'ventana-1': {}, codex: {} }

  /* ---------- Los plugins ---------- */

  /* Los de casa salen de demo-datos.js, con lo que cuenta el núcleo de verdad. Este es de otra persona. */
  const LAMP = { id: 'lampara', name: 'Lámpara', version: '0.3.0', author: 'Ana', description: 'Enciende la luz de tu mesa cuando un agente te necesita.', homepage: '', run: 'node lampara.mjs', agent: null, listens: true, can: null, skins: [], state: 'off', problem: '', on: false, changed: false }
  const BAD = { id: '.mi-plugin', name: 'mi-plugin', state: 'wrong', problem: 'Su steerbar.json tiene un error en la línea 5: falta una coma', on: false, skins: [] }
  let extras = [LAMP], twist = {}, dressed = ''
  function addonsNow() {
    const all = [...SAMPLE.all, ...extras].map(x => ({ ...x, ...twist[x.id] })).sort((x, y) => x.id < y.id ? -1 : 1)
    return { all, agents: SAMPLE.agents.filter(({ id }) => all.find(x => x.id === id).on), skin: SAMPLE.skins[dressed] ?? null, chosen: dressed }
  }
  downloadArt = async (plugin, file) => new Blob([SAMPLE.art[plugin + '/' + file]], { type: 'image/svg+xml' })
  const ORDERS = {
    on: id => { twist[id] = { on: true, state: 'on', problem: '', changed: false } },
    off: id => { twist[id] = { on: false, state: 'off', problem: '', changed: false } },
    skin: id => { dressed = id },
  }

  /* ---------- El núcleo, de mentira ---------- */

  const set = (id, change) => receive({ type: 'session', session: id, online: true, set: change })
  /* Empieza de cero con estas sesiones: { taller: { …cambios } } */
  function open(list = { taller: {} }, plugin = 'ok', more = {}) {
    run++
    state.forEach((_, i) => { state[i] = newState() })
    panel = input.value = offline = pluginError = addonError = ''
    glow = expected = crop = devices = null
    resting = false
    lastActivity = now()
    ;({ extras = [LAMP], twist = {}, dressed = dressed } = more)
    showPin(false)
    drafts.clear()
    unseen.clear()
    stage.hidden = false
    app = 0
    drawFace = realFace
    listed = drawn.tasks = ''      // las filas, de nuevas
    receive({ type: 'hello', shell: false, plugin, chatgpt: { hooks: 'ask', plan: false }, addons: addonsNow(), requests: [], voice: { state: voiced, size: 522e6 }, sessions: Object.entries(list).map(([id, change]) => ({ id, online: true, text: { turn: 'a', from: 0, at: 0, add: '' }, set: { ...SESSION[id](), ...change } })) })
  }
  /* Espera un poco para que se vea el cambio desde el estado normal */
  const later = (fn, ms = 450) => { const mine = run; setTimeout(() => { if (mine === run) fn() }, ms) }
  function ask(id, kind, name, input, rules = []) {
    const request = 'permiso' + ++n, s = sessions.get(id)
    set(id, { status: 'waiting', waitingFor: kind === 'question' ? 'input needed' : 'permission prompt', tools: [...s.tools.map(t => t.end ? t : { ...t, end: now(), status: 'ok' }), { ...tool(request, name, input, 'running'), at: now() }] })
    receive({ type: 'request', request: { id: request, session: id, kind, tool: name, input, rules, agent: '' } })
    return request
  }
  function close(request, by, action) {
    const st = state.find(x => x.notices.some(y => y.id === request)), id = st?.notices.find(y => y.id === request)?.session, s = sessions.get(id)
    if (!s) return
    const others = st.notices.some(x => x.request && x.id !== request)
    set(id, { status: others ? 'waiting' : 'busy', waitingFor: others ? s.waitingFor : '', tools: s.tools.map(t => (t.id !== request ? t : action === 'deny' ? { ...t, end: now(), status: 'denied' } : { ...t, at: now() })) })
    receive({ type: 'closed', request, session: id, by })
    const mine = run
    setTimeout(() => { if (mine === run) set(id, { tools: sessions.get(id).tools.map(t => (t.id === request && !t.end ? { ...t, end: now(), status: 'ok' } : t)) }) }, 2600)
  }
  function say(id, text, speed = 12) {
    const s = sessions.get(id), from = s.text.length, mine = run
    for (let i = 0; i < text.length; i += 4) setTimeout(() => { if (mine === run) receive({ type: 'text', session: id, turn: 'a', from, at: from + i, add: text.slice(i, i + 4) }) }, i * speed)
  }

  /* Un dictado que dice siempre lo mismo */
  const SPEECH = 'Vale, me gusta, pero quiero que salga arriba a la derecha y que no me quite el foco del juego.'.split(' ')
  const tell = (state, more) => receive({ type: 'voice', state: voiced = state, size: 522e6, ...more })
  let spoken = 0, talking = 0
  const words = final => receive({ type: 'heard', text: SPEECH.slice(0, spoken).join(' '), final })
  const dictation = {
    install() {
      let done = 0
      const step = () => {
        done += 0.04
        if (done >= 2) return tell('ready')
        tell('installing', { done: done % 1, unpacking: done >= 1 })
        talking = setTimeout(step, 80)
      }
      step()
    },
    pause() { clearTimeout(talking); tell('missing') },
    remove() { tell('missing') },
    start() {
      spoken = 0
      talking = setInterval(() => {
        receive({ type: 'level', level: spoken < SPEECH.length ? Math.random() : 0 })
        if (spoken < SPEECH.length && Math.random() < 0.3) { spoken++; words(false) }
      }, 100)
    },
    stop() { clearInterval(talking); setTimeout(() => { spoken = SPEECH.length; words(true) }, 400) },
    cancel() { clearInterval(talking) },
  }
  const SCORE = { turns: 23, working: 8040000, longest: 4320000, tokens: 184300, tools: { Bash: 140, Read: 61, Grep: 22, Edit: 48, Write: 9, 'mcp__computer-use__screenshot': 25, 'mcp__computer-use__left_click': 12, WebSearch: 6, Agent: 5, TaskUpdate: 40 }, failed: 7, streak: 87, allowed: 14, denied: 2, files: 18, added: 1240, removed: 310, agents: { count: 5, actions: 120, tokens: 61200 } }

  api = async (path, body) => {
    await pause(60)
    if (path === '/ui/voice') dictation[body.do]()
    if (path === '/ui/score') return { ok: true, ...SCORE }
    if (path === '/ui/addons') { ORDERS[body.action]?.(body.id); return { ok: true, ...addonsNow() } }
    if (path === '/ui/shell' && body.action === 'options') return { ok: true, captured: false, gesture: true, updates: true, version: '1.0.0', ...body }
    if (path === '/ui/answer') setTimeout(close, 80, body.request, 'steerbar', body.answer.action)
    if (path === '/ui/plugin') { later(refresh, 0); return { ok: true, plugin: body.install ? 'ok' : 'missing' } }
    if (path === '/ui/send') {
      const bad = fail
      fail = false
      setTimeout(receive, 100, { type: 'message', id: body.id, status: 'queued' })
      setTimeout(receive, 1700, { type: 'message', id: body.id, ...(bad ? { status: 'refused', reason: 'la conversación se ha cerrado.' } : { status: 'delivered' }) })
    }
    return { ok: true }
  }

  async function write(text, bad = false) {
    open()
    const mine = run
    fail = bad
    opened = true
    refresh()
    await pause(500)
    if (mine !== run) return
    input.value = text
    input.dispatchEvent(new Event('input'))
    await pause(500)
    if (mine !== run) return
    $('chat').requestSubmit()
    await pause(300)
    opened = stage.matches(':hover')
    refresh()
  }
  async function steps(bad) {
    open({ juego: {} })
    const mine = run
    for (const [name, input] of [['Bash', { command: 'npm test', description: 'Pasa las pruebas' }], ['Read', { file_path: 'D:\\juego\\camara.js' }], ['Grep', { pattern: 'rebote' }]]) {
      await pause(1300)
      if (mine !== run) return
      const next = { ...tool('paso' + ++n, name, input, 'running'), at: now() }
      set('juego', { tools: [...sessions.get('juego').tools.map(t => (t.end ? t : { ...t, end: now(), status: bad && t.name === 'Bash' ? 'error' : 'ok' })), next] })
    }
  }
  /* Va a la conversación de un agente que no es Claude */
  const look = id => go(appOfId(id), keyOf(sessions.get(id)))
  /* La app añade cosas que en un navegador no se ven: aquí se le hace creer que está en su ventana */
  const inApp = fn => { shell = true; fn() }
  const child = (command, description) => ({ id: 'aparte' + ++n, session: 'codex', app: 'chatgpt', agent: 's1', kind: 'permission', tool: 'Bash', input: { command, description }, rules: [] })
  /* Un recorte pequeño: un degradado con un cuadro dentro */
  function cut() {
    const w = 264, h = 150, pixels = Array.from({ length: w * h }, (_, i) => {
      const x = i % w, y = Math.floor(i / w)
      return x > 36 && x < 150 && y > 34 && y < 112 ? 0xffad83 : (30 + (y >> 1)) << 16 | (36 + (x >> 2)) << 8 | 110 + (y >> 1)
    })
    return { w, h, pixels, width: 1056, height: 600, readyMs: 41, copyMs: 23 }
  }

  /* La cara sola, repitiendo un gesto. En la app los elige lo que esté pasando (drawFace) */
  const realFace = drawFace
  const GESTURES = { 'En reposo': 'idle', 'Empezando': 'loading', 'Trabajando': 'working', 'Pensando': 'thinking', 'Pide permiso': 'permission', 'Pregunta': 'question', 'Terminado': 'done', 'Error': 'error', 'Lista para crear': 'ready' }
  function gesture(name) {
    open({ tienda: {} })
    $('hide').click()
    // «Lista para crear» es la cara en reposo con otro gesto: tampoco lleva punto
    drawFace = () => { $('face').dataset.mood = name === 'ready' ? 'idle' : name; $('face').classList.toggle('waiting', name === 'permission' || name === 'question') }
    drawFace()
    const mine = run, again = () => { if (mine !== run) return; FaceMotion.show(''); FaceMotion.show(name); setTimeout(again, 3200) }
    again()
  }

  const finish = (id, reason, text = FINAL) => set(id, { status: 'idle', agents: [], turn: { ...sessions.get(id).turn, end: now(), reason }, final: { text }, tools: sessions.get(id).tools.map(t => (t.end ? t : { ...t, end: now(), status: reason === 'aborted' ? 'stopped' : 'ok' })) })
  const idle = phase => ({ tools: [], ...pace(phase) })

  /* Todo seguido, como pasaría de verdad */
  async function whole() {
    open({ taller: { tasks: plan(6, 1), images: [], agents: [], ...idle('think'), turn: { id: 'a', at: now() - 4000, end: 0, reason: '' }, limits: limitsAt(63), context: { percent: 58 } } })
    const mine = run
    const then = async (ms, fn) => { await pause(ms); if (mine !== run) throw 0; fn() }
    try {
      await then(2600, () => set('taller', { agents: HELPERS(), tools: [tool('w1', 'Bash', { command: 'node tablero.mjs', description: 'Prepara el tablero de materiales' }, 'running')] }))
      await then(1800, () => say('taller', 'He terminado de comprobar los mapas de textura. Ahora estoy preparando los materiales reflectantes.'))
      await then(6500, () => set('taller', { tasks: plan(6, 2), context: { percent: 61 }, tools: [PHOTOS] }))
      await then(1800, () => set('taller', { images: [shot(1)] }))
      await then(4200, () => ask('taller', 'permission', 'Bash', { command: 'npm run build', description: 'Compila el proyecto' }, BUILD))
      await then(3200, () => msg.querySelector('.yes')?.click())
      await then(3200, () => set('taller', { tasks: plan(6, 4), limits: limitsAt(64), ...idle('write') }))
      await then(2600, () => { set('taller', { tasks: plan(6, 6) }); finish('taller', 'answer') })
    } catch { /* has pulsado otra prueba */ }
  }

  /* ---------- Los estados, con los números de para-el-diseno.md ---------- */

  const STATES = {
    'Siempre a la vista': [
      [1, 'Qué hace ahora', { 'Una acción': () => open(), 'Pensando': () => { open(); later(() => set('taller', idle('think'))) }, 'Escribiendo': () => { open(); later(() => set('taller', idle('write'))) }, 'Frase larga': () => { open(); later(() => set('taller', { tools: [tool('x', 'Bash', { command: 'x', description: 'Compara las texturas nuevas con las de referencia' }, 'running')] })) } }],
      [2, 'El plan', { '6 puntos': () => open(), '12 puntos': () => open({ taller: { tasks: plan(12, 6) } }), '1 punto': () => open({ taller: { tasks: plan(1, 0) } }), 'Acaba uno': () => { open(); later(() => set('taller', { tasks: plan(6, 3) })) } }],
      [3, 'El título', { 'Largo': () => open(), 'Corto': () => open({ taller: { name: 'Vestuario' } }) }],
      [4, 'El uso', { '64 %': () => open(), '82 %': () => { open(); later(() => set('taller', { limits: limitsAt(82) })) }, '97 %': () => { open(); later(() => set('taller', { limits: limitsAt(97) })) } }],
      [5, 'Últimas acciones', { 'Van saliendo': () => steps(false), 'Una falla': () => steps(true) }],
      [26, 'La cara', Object.fromEntries(Object.entries(GESTURES).map(([label, name]) => [label, () => gesture(name)]))],
    ],
    'Lo que va saliendo': [
      [6, 'Lo que acaba de decir', { 'Una línea': () => { open(); later(() => say('taller', 'Ya tengo las dos primeras fotos.')) }, 'Ocho líneas': () => { open(); later(() => say('taller', 'He terminado de comprobar los mapas de textura. Las gafas usaban el mapa de rugosidad de la rueda, y por eso brillaban tanto.\n\nAhora preparo los materiales y repito las fotos de los otros cinco tableros con la misma luz, para que se puedan comparar.')) }, 'Más larga': () => { open(); later(() => say('taller', FINAL, 3)) } }],
      [7, 'Capturas', { 'Una': () => { open(); later(() => set('taller', { images: [...sessions.get('taller').images, shot(2)] })) }, 'Varias': () => { open(); later(() => set('taller', { images: [...sessions.get('taller').images, shot(2), shot(3), shot(1)] })) } }],
      [8, 'Final', { 'Ha terminado': () => { open(); later(() => { set('taller', { tasks: plan(6, 6) }); finish('taller', 'answer') }) }, 'Error': () => { open(); later(() => finish('taller', 'error', 'Se ha cortado la conexión con el servidor de Claude. Escribe «sigue» para continuar donde estaba.')) }, 'Parado a mano': () => { open({ juego: {} }); later(() => finish('juego', 'aborted')) }, 'En otra sesión': () => { open({ taller: {}, juego: {} }); later(() => finish('juego', 'answer')) } }],
    ],
    'Esperan tu respuesta': [
      [9, 'Permiso', { 'Comando corto': () => { open({ juego: {} }); later(() => ask('juego', 'permission', 'Bash', { command: 'npm run build', description: 'Compila el proyecto' }, BUILD)) }, 'Comando largo': () => { open(); later(() => ask('taller', 'permission', 'Bash', { command: LONG }, [{ toolName: 'Bash', ruleContent: 'node scripts/empaqueta.mjs:*' }])) }, 'Cambiar un archivo': () => { open({ juego: {} }); later(() => ask('juego', 'permission', 'Edit', { file_path: 'D:\\juego\\jugador.js', old_string: 'const SALTO = 9', new_string: 'const SALTO = 10.8\nconst ESPERA = 80' })) }, 'Un plan': () => { open(); later(() => ask('taller', 'plan', 'ExitPlanMode', { plan: '# Subir el salto\n\n1. Medir la altura de ahora.\n2. Cambiar la fuerza en `jugador.js`.\n3. Pasar las pruebas.' })) }, 'Dos a la vez': () => { open({ juego: {} }); later(() => { ask('juego', 'permission', 'Bash', { command: 'npm run build' }, BUILD); ask('juego', 'permission', 'Bash', { command: 'rm -r capturas/viejas' }) }) }, 'Contestado en Claude': () => { open({ juego: {} }); later(() => { ask('juego', 'permission', 'Bash', { command: 'npm run build' }, BUILD); later(() => close(topNotice(0).id, 'app'), 1600) }) } }],
      [10, 'Pregunta', { 'Una': () => { open({ juego: {} }); later(() => ask('juego', 'question', 'AskUserQuestion', { questions: [JUMP] })) }, 'Marcar varias': () => { open(); later(() => ask('taller', 'question', 'AskUserQuestion', { questions: [READY] })) }, 'Tres seguidas': () => { open({ juego: {} }); later(() => ask('juego', 'question', 'AskUserQuestion', { questions: [JUMP, LAND, READY] })) } }],
      [11, 'Ventana de Claude', { 'Abierta': () => { open(); later(() => set('taller', { status: 'waiting', waitingFor: 'dialog open', tools: [tool('ventana', 'mcp__computer-use__request_access', { apps: 'Unity' }, 'running')] })) }, 'Cerrada': () => { if (sessions.has('taller')) set('taller', { status: 'busy', waitingFor: '', tools: [PHOTOS] }) } }],
    ],
    'Al pasar el ratón': [
      [12, 'Escribirle', { 'Enviar': () => write('Haz el salto más alto'), 'No le llega': () => write('Haz el salto más alto', true) }],
      [13, 'Paneles', { 'Sesiones': () => { open({ taller: {}, juego: {}, tienda: {} }); openPanel('sessions') }, 'Subagentes': () => { open(); openPanel('agents') }, 'Capturas': () => { open(); openPanel('shots') }, 'Respuesta': () => { open({ tienda: {} }); openPanel('final') }, 'Rendimiento': () => { open(); openPanel('usage') } }],
      [14, 'Ocultar y barra', { 'Ocultar': () => setTimeout(() => $('hide').click()), 'Volver': () => { stage.hidden = false; refresh() }, 'ChatGPT': () => { open(BOTH); visit(1) }, 'Claude': () => { open(BOTH); visit(1); later(() => visit(0)) }, 'ChatGPT te espera': () => { open(BOTH); later(() => ask('codex', 'permission', 'Bash', { command: 'npm run build', description: 'Compila el proyecto' })) }, 'Conexiones': () => { open(); openPanel('add') } }],
    ],
    'Otros': [
      [15, 'Pestañas', { 'Dos': () => open({ taller: {}, juego: {} }), 'Tres': () => open({ taller: {}, juego: {}, tienda: {} }), 'Cinco': () => open({ taller: {}, juego: {}, tienda: {}, notas: {}, viaje: {} }), 'Siete': () => open({ taller: {}, juego: {}, tienda: {}, notas: {}, viaje: {}, musica: {}, fotos: {} }), 'Llega otra': () => { open({ taller: {}, tienda: {} }); later(() => set('juego', SESSION.juego()), 900) }, 'Se cierra la que ves': () => { open({ taller: {}, tienda: {} }); go(0, 'tienda'); later(() => receive({ type: 'session', session: 'tienda', online: false, set: {} }), 900) }, 'Una nueva': () => { open({ taller: {}, juego: {} }); fresh(0) }, 'Otra termina': () => { open({ taller: {}, juego: {} }); later(() => { finish('juego', 'answer'); later(() => { for (const n of state[0].notices) n.far = true; refresh() }, 2500) }) }, 'Otra pide permiso': () => { open({ taller: {}, juego: {}, tienda: {} }); later(() => ask('juego', 'permission', 'Bash', { command: 'npm run build', description: 'Compila el proyecto' }, BUILD), 900) } }],
      [16, 'Sin nada que enseñar', { 'Sin conexión': () => { open(); offline = 'Reintentando…'; refresh() }, 'Sin conectar': () => open({}, 'missing'), 'Sin sesiones': () => open({}) }],
    ],
    'Lo que añade la app': [
      [17, 'Dictado', { 'Sin descargar': () => { open(); tell('missing'); openPanel('dictate') }, 'Descargarlo': () => { open(); openPanel('dictate'); dictation.install() }, 'Listo': () => { open(); tell('ready'); openPanel('dictate') }, 'Hablar': () => { open(); tell('ready'); later(() => speak(true)) }, 'Falla': () => { open(); tell('ready', { error: 'No encuentro ningún micrófono.' }) } }],
      [18, 'Partida', { 'Toda la conversación': () => { open(); openPanel('score') } }],
      [19, 'Preferencias', { 'Opciones': () => { open(); inApp(() => openPanel('options')) }, 'Qué pestañas se ven': () => { open({ taller: {}, juego: {}, tienda: {} }); openPanel('filters') }, 'Título y favoritos': () => { open(); editSession(sessions.get('taller')) }, 'Fijada en su sitio': () => { open(); showPin(true) } }],
      [20, 'Recortar la pantalla', { 'Copiado': () => { open(); inApp(() => { cropProvider = 0; previewCrop(cut()) }) }, 'No se ha podido': () => { open(); previewCrop({ error: 'Windows no ha dejado copiar el recorte. Vuelve a probar.' }) } }],
      [21, 'Permisos de subagentes', { 'Uno': () => { open({ taller: {}, codex: { agents: HELPERS() } }); receive({ type: 'request', request: child('npm run build', 'Compila el proyecto') }); openPanel('approvals') }, 'Varios': () => { open({ taller: {}, codex: { agents: HELPERS() } }); for (const c of ['npm run build', 'npm test', 'git status']) receive({ type: 'request', request: child(c, 'Lo necesita para seguir') }); openPanel('approvals') } }],
      [22, 'Al abrir', { 'Empezando': () => { open({}); awaitingSnapshot = true; refresh() }, 'Bienvenida': () => { open({}, 'missing', { twist: { hermes: { on: false }, pi: { on: false } } }); gpt = { hooks: 'none' }; devices = { claude: false, chatgpt: false }; refresh() }, 'Primeros pasos': () => { open({}, 'missing'); devices = { claude: true, chatgpt: true }; inApp(startSetup) }, 'Los de ChatGPT': () => { open({}); devices = { claude: true, chatgpt: true }; inApp(startSetup); turnTo(1) }, 'Cómo se ve': () => { open({}); devices = { claude: true, chatgpt: true }; inApp(startSetup); turnTo(2) }, 'Y cómo la usas': () => { open({}); devices = { claude: true, chatgpt: true }; inApp(startSetup); turnTo(3) }, 'Lista para crear': () => { open({ tienda: {} }); lastActivity = 0; refresh() } }],
    ],
    'Plugins': [
      [23, 'Agentes que añaden', { 'Hermes trabaja': () => { open({ taller: {}, hermes: {} }); look('hermes') }, 'Pi trabaja': () => { open({ taller: {}, pi: {} }); look('pi') }, 'Pi ha terminado': () => { open({ taller: {}, pi: {} }); look('pi'); later(() => finish('pi', 'answer')) }, 'Hermes te pregunta': () => { open({ taller: {}, hermes: {} }); look('hermes'); later(() => set('hermes', { status: 'waiting', waitingFor: 'input needed', asking: [JUMP] }), 100) }, 'Sin conversaciones': () => { open(); visit(seat('pi')) }, 'No funciona': () => { open({ taller: {} }, 'ok', { twist: { pi: { state: 'broken', problem: 'Su programa se ha cerrado sin decir por qué' } } }); visit(seat('pi')) } }],
      [24, 'Panel', { 'Los que hay': () => { open(); openPanel('plugins') }, 'Antes de encenderlo': () => { open(); showPlugin('lampara') }, 'Encendido': () => { open(); showPlugin('hermes') }, 'Ha cambiado': () => { open({ taller: {} }, 'ok', { twist: { hermes: { changed: true } } }); showPlugin('hermes') }, 'No funciona': () => { open({ taller: {} }, 'ok', { twist: { pi: { state: 'broken', problem: 'Su programa se ha cerrado sin decir por qué' } } }); showPlugin('pi') }, 'Mal hecho': () => { open({ taller: {} }, 'ok', { extras: [LAMP, BAD] }); showPlugin(BAD.id) } }],
      [25, 'Apariencia', { 'Elegir': () => { open(); openPanel('skins') }, 'Oscura': () => open({ taller: {} }, 'ok', { dressed: '' }), 'Clara': () => open({ taller: {}, juego: {}, codex: {} }, 'ok', { dressed: 'steerbar/clara' }), 'Clara · ChatGPT': () => { open({ taller: {}, juego: {}, codex: {} }, 'ok', { dressed: 'steerbar/clara' }); look('codex') }, ...Object.fromEntries(Object.keys(SAMPLE.skins).filter(id => !id.startsWith('steerbar/')).flatMap(id => ['taller', 'codex', 'hermes'].map(who => [SAMPLE.all.find(x => id.startsWith(x.id + '/')).skins.find(s => id.endsWith('/' + s.id)).name + ' · ' + APPS[seat(SESSION[who]().app)].name, () => { open({ taller: {}, juego: {}, codex: {}, hermes: {} }, 'ok', { dressed: id }); look(who) }]))) }],
    ],
    'Dónde está la tarjeta': [
      ['', 'Las barras', { 'Arriba': 'arriba', 'A la izquierda': 'izquierda' }],
      ['', 'Fondo', { 'Juego': 'game', 'Claro': 'light', 'Oscuro': 'dark' }],
      ['', 'Efectos de Windows', { 'Apagados': 'calm' }],
    ],
  }

  /* ---------- La página de pruebas ---------- */

  const style = el('style')
  style.textContent = `
    body{background:#efe6e1;color:#1b100c;color-scheme:light}
    #window{position:fixed;inset:0 auto auto 0;display:flex;align-items:flex-start;width:494px;height:min(900px,100vh);overflow:hidden;background:center/cover;color:var(--text);color-scheme:dark}
    #window .stage{max-height:calc(min(900px,100vh) - 52px)}
    #window .arriba{align-self:flex-end}
    #demo{position:absolute;inset:0 0 auto 494px;padding:26px clamp(18px,3vw,44px) 60px;font-size:16px;line-height:1.5}
    #demo h1{margin:0;font-size:27px;line-height:1.15}
    #demo h2{margin:26px 0 4px;font-size:16px}
    #demo p{margin:7px 0 16px;max-width:64ch}
    #demo li{display:flex;flex-wrap:wrap;gap:6px 14px;align-items:center;padding:7px 0;border-top:1px solid #dccfc8}
    #demo ol{margin:0;padding:0;list-style:none}
    #demo li b{flex:0 0 215px;font-weight:400}
    #demo li i{display:inline-block;width:26px;font-style:normal;color:#7a6259;font-variant-numeric:tabular-nums}
    #demo li span{display:flex;flex-wrap:wrap;gap:6px}
    #demo button{min-height:36px;padding:0 13px;border-radius:11px;background:#fff;color:#1b100c;font-size:15px;transition:transform .16s cubic-bezier(.23,1,.32,1)}
    #demo button:hover{background:#ffe0d3}
    #demo button:active{transform:scale(.97)}
    #demo .on{background:#ff6f4a;color:#1b0a04}
    #demo .all{min-height:46px;padding:0 20px;border-radius:14px;background:#1b100c;color:#fff;font-weight:600}
    #demo .all:hover{background:#3b241b}
    @media(max-width:900px){
      #demo{position:fixed;inset:auto 0 0;max-height:42vh;overflow:auto;padding:16px 16px 24px;background:#efe6e1;box-shadow:0 -10px 30px #0004}
      #demo li b{flex-basis:100%}
    }`
  document.head.append(style)
  const FLOOR = { game: `url("${scene(1, 494, 900)}")`, light: 'linear-gradient(#fff,#f1f1f1)', dark: 'linear-gradient(#15171c,#0b0c0f)' }
  const demo = $('demo'), all = el('button', 'all', 'Ver un turno entero')
  demo.append(el('h1', '', 'Steerbar, estado a estado'), el('p', '', 'A la izquierda está la ventana a tamaño real. Los números son los de la lista de estados. Pasa el ratón por la tarjeta para que salgan las barras.'), all)
  all.onclick = whole
  for (const [group, list] of Object.entries(STATES)) {
    const ol = el('ol')
    for (const [number, name, cases] of list) {
      const li = el('li'), title = el('b'), row = el('span')
      if (number) title.append(el('i', '', String(number)))
      title.append(name)
      for (const [label, act] of Object.entries(cases)) {
        const b = el('button', '', label)
        b.type = 'button'
        if (typeof act === 'function') b.onclick = () => { for (const x of demo.querySelectorAll('.case.on')) x.classList.remove('on'); b.classList.add('case', 'on'); act() }
        else if (FLOOR[act]) b.onclick = () => { $('window').style.backgroundImage = FLOOR[act]; for (const x of row.children) x.classList.toggle('on', x === b) }
        else b.onclick = () => { b.classList.toggle('on', (act === 'calm' ? document.documentElement : stage).classList.toggle(act)); refresh() }
        row.append(b)
        if (act === 'game') b.click()
      }
      li.append(title, row)
      ol.append(li)
    }
    demo.append(el('h2', '', group), ol)
  }
  // La web enseña esta misma tarjeta en su portada, con un guion suyo (web/muestra.js)
  window.DEMO = { STATES, open, set, ask, say, finish, tool, later }
  demo.hidden = false
  open()
}
