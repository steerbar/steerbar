// Lo que Steerbar ve: texto en vivo, herramientas, subagentes, tareas, capturas y límites
import { test } from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { montar, T, H, espera } from './banco.mjs'
import { herramientasDeLaApp } from './anfitrion.mjs'

const FOTO = 'iVBORw0KGgoAAAANSUhEUgAAAEAAAAAwCAIAAAAuKetIAAAAZElEQVR4nO3PUQkAIBTAwBfHOMY2liH8OITBAtzm7PV1wwUNaEEDWtCAFjSgBQ1oQQNa0IAWNKAFDWhBA1rQgBY0oAUNaEEDWtCAFjSgBQ1oQQNa0IAWNKAFDWhBA1rQgBY8dgGMoQDivq/y5gAAAABJRU5ErkJggg=='

test('texto en vivo, herramientas y respuesta final', async t => {
  const b = await montar({ guiones: { dos: [
    [T('Voy a mirar los materiales del tablero antes de tocar nada.'), H('Bash', { command: 'echo hola', description: 'Saludar' })],
    [T('Todo listo:'), T('el tablero está preparado.')],
  ] }, ritmo: 15 })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  const s = b.abrirSesion({ proyecto: 'TallerRopa' })
  s.enviar('Prepara el tablero [[guion:dos]]')
  const v = await hud.hasta(h => { const x = h.sesion('TallerRopa'); return x?.final && x.status === 'idle' && x }, 'el final del turno')
  assert.equal(v.online, true)
  assert.match(v.title, /^Prepara el tablero/)
  assert.equal(v.final.text, 'Todo listo:\nel tablero está preparado.')
  assert.equal(v.turn.reason, 'answer')
  assert.equal(hud.texto(v.id), 'Voy a mirar los materiales del tablero antes de tocar nada.\n\nTodo listo:\nel tablero está preparado.')
  assert.ok(hud.historia.filter(m => m.type === 'text').length > 4, 'el texto llega por trozos')
  assert.deepEqual(v.tools.map(x => [x.name, x.status, x.input.command]), [['Bash', 'ok', 'echo hola']])
  assert.ok(hud.historia.some(m => m.type === 'session' && m.set.pace?.phase === 'write'))
})

test('capturas y límites de uso', async t => {
  const b = await montar({ guiones: { foto: [ [H('Read', { file_path: 'foto.png' })], [T('Es naranja.')] ] } })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  // Con una suscripción simulada la API informa de los límites
  const s = b.abrirSesion({ extra: { ANTHROPIC_API_KEY: null, CLAUDE_CODE_OAUTH_TOKEN: 'ficticio-solo-para-la-api-simulada' } })
  fs.writeFileSync(path.join(s.cwd, 'foto.png'), Buffer.from(FOTO, 'base64'))
  s.enviar('Mira la foto [[guion:foto]]')
  const v = await hud.hasta(h => { const x = h.sesion('proyecto'); return x?.status === 'idle' && x.images?.length && x.limits?.length && x }, 'la captura y los límites')
  const r = await hud.imagen(v.images[0].id)
  assert.equal(r.headers.get('content-type'), 'image/png')
  assert.equal(Buffer.from(await r.arrayBuffer()).toString('base64'), FOTO)
  assert.deepEqual(v.limits.map(l => [l.kind, l.percentUsed]), [['five_hour', 64], ['seven_day', 31]])
})

test('subagentes: cuántos hay y qué hace cada uno', async t => {
  const b = await montar({ guiones: {
    agentes: [ [T('Lanzo dos.'), H('Agent', { description: 'Buscar texturas', prompt: 'Busca [[guion:sub1]]', subagent_type: 'general-purpose' }), H('Agent', { description: 'Medir luz', prompt: 'Mide [[guion:sub2]]', subagent_type: 'general-purpose' })], [T('Los dos han vuelto.')], [T('Nada más.')], [T('Nada más.')] ],
    sub1: [ [H('Bash', { command: 'echo texturas' })], [espera(1500), T('Texturas encontradas.')] ],
    sub2: [ [H('Bash', { command: 'echo luz' })], [espera(500), T('Luz medida.')] ],
  } })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  b.abrirSesion().enviar('Reparte el trabajo [[guion:agentes]]')
  const activos = x => x?.agents?.filter(a => !a.end) ?? []
  await hud.hasta(h => activos(h.sesion('proyecto')).length === 2, 'dos subagentes activos')
  await hud.hasta(h => activos(h.sesion('proyecto')).length === 1, 'uno terminado')
  const v = await hud.hasta(h => { const x = h.sesion('proyecto'); return x.status === 'idle' && !activos(x).length && x }, 'todos terminados')
  assert.ok(v.tools.some(x => x.agent && x.input.command === 'echo texturas'), 'se sabe qué herramienta usa cada subagente')
  const vistos = hud.historia.filter(m => m.type === 'session' && m.set.agents?.length).flatMap(m => m.set.agents.map(a => a.name))
  assert.deepEqual([...new Set(vistos)].sort(), ['Buscar texturas', 'Medir luz'])
})

test('lista de tareas, cuando Claude la usa', async t => {
  const b = await montar({ guiones: { tareas: [
    [H('TaskCreate', { subject: 'Sacar fotos', description: 'd', activeForm: 'Sacando fotos' }), H('TaskCreate', { subject: 'Montar tablero', description: 'd', activeForm: 'Montando tablero' })],
    [H('TaskUpdate', { taskId: '1', status: 'completed' }), H('TaskUpdate', { taskId: '2', status: 'in_progress' })],
    [espera(300), T('Listo.')],
  ] } })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  b.abrirSesion({ extra: { CLAUDE_CODE_ENABLE_TODO_TOOLS: '1' } }).enviar('Haz la lista [[guion:tareas]]')
  const v = await hud.hasta(h => { const x = h.sesion('proyecto'); return x?.tasks?.[1]?.status === 'in_progress' && x }, 'las tareas')
  assert.deepEqual(v.tasks.map(x => [x.subject, x.status]), [['Sacar fotos', 'completed'], ['Montar tablero', 'in_progress']])
})

test('ritmo: tokens reales y en qué se va el tiempo de cada turno', async t => {
  const b = await montar({ guiones: {
    ritmo: [
      [{ latencia: 400 }, { tokens: 900 }, { ensilencio: 700 }, T('Lanzo uno y luego creo el archivo.'), H('Agent', { description: 'Medir', prompt: 'Mide [[guion:sub]]', subagent_type: 'general-purpose' })],
      [{ tokens: 60 }, H('Bash', { command: 'touch prueba.txt' })],
      [{ tokens: 30 }, T('Hecho.')],
    ],
    sub: [ [{ tokens: 200 }, T('Medido.')] ],
  } })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  b.abrirSesion().enviar('Trabaja [[guion:ritmo]]')
  await hud.hasta(h => h.sesion('proyecto')?.pace.phase === 'think' && h.sesion('proyecto').pens[0]?.since, 'que piense, aunque no lo enseñe')
  const p = await hud.hasta(h => [...h.permisos.values()][0], 'el permiso')
  await hud.hasta(h => h.sesion('proyecto').pace.phase === 'you', 'la espera por ti')
  await new Promise(r => setTimeout(r, 600))
  await hud.responder(p.id, { action: 'once' })
  const { pace, pens } = await hud.hasta(h => { const x = h.sesion('proyecto'); return x.turn?.end && x.pace.steps.length === 4 && x }, 'el final')
  assert.equal(pace.tokens, 1190, 'suma los pasos de la conversación y los del subagente')
  assert.deepEqual(pace.steps.map(x => x.tokens).sort((x, y) => x - y), [30, 60, 200, 900])
  assert.equal(pace.phase, '')
  assert.deepEqual(pens, [])
  const { wait, think, write, tool, you } = pace.spent
  assert.ok(wait >= 380 && think >= 680 && you >= 580 && write > 0 && tool > 0, JSON.stringify(pace.spent))
  const primero = pace.steps.find(x => x.tokens === 900)
  assert.ok(primero.wait >= 380 && primero.think >= 680 && primero.chars > 40, JSON.stringify(primero))
})

test('el plan que Claude enseña en la app de escritorio, también al reanudar', async t => {
  const plan = datos => H('mcp__ccd_turn__update_plan', datos)
  const puntos = ['Sacar dos fotos', 'Preparar el tablero', 'Verlo en el juego', 'Dejarlo apuntado']
  const b = await montar({ guiones: {
    plan: [
      [plan({ scope: 'first_task', items: puntos.map((content, i) => ({ content, status: i ? 'pending' : 'in_progress' })) })],
      [espera(200), plan({ advance: true })],
      [plan({ items: 'mal' })],
      [espera(200), plan({ done: [2], start: 3 })],
      [T('Me falta un punto.')],
    ],
    sigue: [ [plan({ advance: true })], [espera(200), H('mcp__ccd_turn__wrap_up')], [T('Todo hecho.')] ],
    otro: [ [T('De nada.')] ],
  } })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  const opciones = {
    mcpServers: herramientasDeLaApp(async (n, datos) => { if (datos.items === 'mal') throw new Error('No vale') }),
    allowedTools: ['mcp__ccd_turn'],
  }
  const estados = x => x.tasks.map(p => ({ completed: '✓', in_progress: '◉', pending: '○' })[p.status]).join('')
  const vistos = () => [...new Set(hud.historia.filter(m => m.type === 'session' && m.set.tasks).map(m => estados(m.set)))]
  const listo = texto => hud.hasta(h => { const x = h.sesion('proyecto'); return x?.status === 'idle' && x.final?.text === texto && x }, texto)
  const s = b.abrirSesion({ opciones })
  s.enviar('Prepáralo [[guion:plan]]')
  const v = await listo('Me falta un punto.')
  assert.deepEqual(v.tasks.map(p => p.subject), puntos)
  assert.deepEqual(vistos(), ['', '◉○○○', '✓◉○○', '✓✓◉○'], 'una llamada que falla no cambia nada')
  s.cerrar()
  await s.fin

  const r = b.abrirSesion({ opciones: { ...opciones, resume: v.id } })
  r.enviar('Sigue [[guion:sigue]]')
  await listo('Todo hecho.')
  assert.deepEqual(vistos().slice(4), ['✓✓✓◉', '✓✓✓✓'], 'sigue por donde iba')
  r.enviar('Gracias [[guion:otro]]')
  assert.deepEqual((await listo('De nada.')).tasks, [], 'un plan acabado no se queda para el siguiente encargo')
})

test('el título que le pone la app de escritorio', async t => {
  const b = await montar({ guiones: { uno: [[T('Hola.')]] } })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  b.abrirSesion().enviar('Hazme un tablero con todos los materiales [[guion:uno]]')
  const v = await hud.hasta(h => { const x = h.sesion('proyecto'); return x?.status === 'idle' && x.turn?.end && x }, 'el turno')
  assert.equal(v.name, undefined)
  const carpeta = path.join(b.casa, '.config/Claude/claude-code-sessions/cuenta/organizacion')
  const poner = title => { fs.mkdirSync(carpeta, { recursive: true }); fs.writeFileSync(path.join(carpeta, 'local_1.json'), JSON.stringify({ sessionId: 'local_1', cliSessionId: v.id, title, titleSource: 'auto' })) }
  poner('Tablero de materiales')
  await hud.hasta(h => h.sesion('proyecto').name === 'Tablero de materiales', 'el título', 6000)
  poner('Tablero de materiales: gafas y rueda')
  await hud.hasta(h => h.sesion('proyecto').name?.endsWith('gafas y rueda'), 'el cambio de título', 6000)
  const registro = fs.readFileSync(path.join(b.datos, 'registro.txt'), 'utf8')
  assert.match(registro, /título nuevo, de la app de escritorio/)
  assert.doesNotMatch(registro, /materiales|gafas|proyecto/, 'el registro no cuenta de qué trata nada')
})
