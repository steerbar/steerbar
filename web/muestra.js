'use strict'
/* Steerbar · la tarjeta de la portada
   Es la de la app, con un encargo inventado: subir el salto de un juego. La página que la lleva le
   dice qué enseñar, y ella le cuenta cómo está la cara y qué se le ha contestado. */
{
  const { STATES, open, set, ask, say, finish, tool, later } = DEMO
  const tell = more => parent.postMessage({ steerbar: true, ...more }, '*')
  const GAME = 'D:\\juego\\', POINTS = ['Leer cómo salta ahora', 'Subir la fuerza del salto', 'Pasar las pruebas', 'Contar el cambio']
  const plan = done => POINTS.map((subject, i) => ({ id: String(i), subject, status: i < done ? 'completed' : i === done ? 'in_progress' : 'pending' }))
  const JUMP = { question: '¿Qué salto prefieres?', header: 'Salto', options: [{ label: 'Más alto', description: 'Sube un 20 % y tarda lo mismo en caer' }, { label: 'Más largo', description: 'La misma altura, pero llega más lejos' }] }
  const BARE = { dressed: '' }      // sin apariencia: la muestra recuerda la última que se le puso
  let story = 0, steps = 0, answered = () => {}

  const stay = () => { kept = true; refresh() }
  function step(name, input, more) {
    const past = sessions.get('juego').tools.map(t => (t.end ? t : { ...t, end: Date.now(), status: 'ok' }))
    set('juego', { tools: [...past, { ...tool('salto' + ++steps, name, input, 'running'), at: Date.now() }], ...more })
  }

  async function errand() {
    const mine = ++story
    const then = async (ms, fn) => { await new Promise(r => setTimeout(r, ms)); if (mine !== story) throw 0; return fn() }
    open({ juego: { name: 'Subir el salto del jugador', tasks: plan(0), tools: [], agents: [], images: [], context: { percent: 12 }, turn: { id: 'a', at: Date.now(), end: 0, reason: '' } } }, 'ok', BARE)
    stay()
    try {
      await then(1100, () => step('Read', { file_path: GAME + 'jugador.js' }))
      await then(1700, () => step('Grep', { pattern: 'gravedad' }))
      await then(1500, () => say('juego', 'El salto depende de dos números: la fuerza y la gravedad. Subo solo la fuerza.'))
      await then(3200, () => step('Edit', { file_path: GAME + 'jugador.js' }, { tasks: plan(1) }))
      // Aquí espera a quien esté mirando. Es lo mismo que hace la app: nada se aprueba porque pase el tiempo
      const reply = new Promise(r => { answered = r })
      await then(2400, () => { set('juego', { tasks: plan(2) }); ask('juego', 'permission', 'Bash', { command: 'npm test', description: 'Pasa las pruebas' }, [{ toolName: 'Bash', ruleContent: 'npm test' }]) })
      const { action } = await reply, yes = action !== 'deny'
      await then(yes ? 3400 : 900, () => set('juego', { tasks: plan(3) }))
      await then(1300, () => {
        set('juego', { tasks: plan(4) })
        finish('juego', 'answer', 'El salto ya sube **un 20 % más**' + (yes ? ' y las pruebas pasan.' : '. Las pruebas no las he pasado, como me has dicho.') + '\n\nHe tocado un archivo:\n\n- `jugador.js`: la fuerza del salto pasa de 9 a 10,8.')
        tell({ jump: 'alto' })
      })
    } catch { /* se ha elegido otra cosa */ }
  }

  const state = (group, name, label) => () => { story++; open({}, 'ok', BARE); STATES[group].find(x => x[1] === name)[2][label](); stay() }
  const CASES = {
    encargo: errand,
    pregunta: () => { story++; open({ juego: {} }, 'ok', BARE); stay(); later(() => ask('juego', 'question', 'AskUserQuestion', { questions: [JUMP] })) },
    varias: state('Otros', 'Pestañas', 'Otra pide permiso'),
    agente: state('Plugins', 'Agentes que añaden', 'Hermes trabaja'),
    apariencia: () => { story++; open({ juego: {} }, 'ok', { dressed: 'papel-claro/papel' }); stay() },
  }
  addEventListener('message', e => {
    if (e.source !== parent) return
    if (e.data?.hello) tell({ ready: true })
    if (Object.hasOwn(CASES, e.data?.show)) CASES[e.data.show]()
  })

  const send = api
  api = (path, body) => {
    if (path === '/ui/answer') {
      answered(body.answer)
      const pick = Object.values(body.answer.answers ?? {})[0]
      if (pick) later(() => tell({ jump: /largo/.test(pick) ? 'largo' : 'alto' }), 900)
    }
    return send(path, body)
  }
  const face = $('face'), mood = () => tell({ mood: face.dataset.mood ?? '' })
  new MutationObserver(mood).observe(face, { attributes: true, attributeFilter: ['data-mood'] })
  open({ juego: { tasks: plan(0), tools: [], agents: [], images: [] } })
  stay()
  tell({ ready: true })
}
