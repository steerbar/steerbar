// Lo que se hace desde Steerbar: permisos, preguntas, planes y mensajes
import { test } from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { montar, T, H, espera } from './banco.mjs'

const crear = { command: 'touch prueba.txt', description: 'Crear un archivo' }
const reposo = proyecto => h => { const s = h.sesion(proyecto); return s?.status === 'idle' && s.turn?.end && s }
const ultimoResultado = b => JSON.stringify(b.peticiones.filter(p => p.guion).at(-1).mensajes.at(-1))

async function pedirPermiso(t, pasos = [[H('Bash', crear)], [T('Hecho.')]]) {
  const b = await montar({ guiones: { permiso: pasos } })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  const s = b.abrirSesion()
  s.enviar('Crea el archivo [[guion:permiso]]')
  const p = await hud.hasta(h => [...h.permisos.values()][0], 'el permiso')
  return { b, hud, s, p, archivo: path.join(s.cwd, 'prueba.txt') }
}

test('permitir una vez', async t => {
  const { hud, s, p, archivo } = await pedirPermiso(t)
  assert.equal(p.kind, 'permission')
  assert.equal(p.tool, 'Bash')
  assert.equal(p.input.command, 'touch prueba.txt', 'se ve el comando entero')
  await hud.hasta(h => h.sesion('proyecto').status === 'waiting', 'el estado de espera', 1000)
  assert.equal(fs.existsSync(archivo), false)
  assert.equal((await hud.responder(p.id, { action: 'once' })).estado, 200)
  await hud.hasta(reposo('proyecto'), 'el final')
  assert.equal(fs.existsSync(archivo), true)
  assert.equal(s.permisos.length, 1, 'la aplicación también lo ha enseñado')
  assert.ok(s.permisos[0].cancelado, 'y lo ha retirado sola')
  assert.equal(hud.historia.find(m => m.type === 'closed').by, 'steerbar')
  assert.equal((await hud.responder(p.id, { action: 'once' })).estado, 409, 'no se puede responder dos veces')
})

test('denegar y decir qué hacer', async t => {
  const { b, hud, p, archivo } = await pedirPermiso(t)
  await hud.responder(p.id, { action: 'deny', text: 'Llámalo ensayo.txt' })
  await hud.hasta(reposo('proyecto'), 'el final')
  assert.equal(fs.existsSync(archivo), false)
  assert.match(ultimoResultado(b), /Llámalo ensayo\.txt/, 'Claude lee la indicación')
})

test('permitir siempre guarda la regla que propone Claude', async t => {
  const { hud, s, p } = await pedirPermiso(t, [[H('Bash', crear)], [H('Bash', crear)], [T('Hecho.')]])
  assert.deepEqual(p.rules, [{ toolName: 'Bash', ruleContent: 'touch prueba.txt' }])
  await hud.responder(p.id, { action: 'always' })
  await hud.hasta(reposo('proyecto'), 'el final')
  assert.equal(s.permisos.length, 1, 'la segunda vez no pregunta')
  assert.deepEqual(JSON.parse(fs.readFileSync(path.join(s.cwd, '.claude/settings.local.json'))).permissions.allow, ['Bash(touch prueba.txt)'])
})

test('permitir en esta sesión no guarda nada en el disco', async t => {
  const { hud, s, p } = await pedirPermiso(t, [[H('Bash', crear)], [H('Bash', crear)], [T('Hecho.')]])
  await hud.responder(p.id, { action: 'session' })
  await hud.hasta(reposo('proyecto'), 'el final')
  assert.equal(s.permisos.length, 1)
  assert.equal(fs.existsSync(path.join(s.cwd, '.claude')), false)
})

test('si se responde en Claude, el aviso se retira de Steerbar', async t => {
  const { hud, s, p, archivo } = await pedirPermiso(t)
  s.permisos[0].responder({ behavior: 'allow', updatedInput: s.permisos[0].datos })
  await hud.hasta(h => !h.permisos.has(p.id), 'la retirada del aviso', 3000)
  assert.equal(hud.historia.find(m => m.type === 'closed').by, 'app')
  await hud.hasta(reposo('proyecto'), 'el final')
  assert.equal(fs.existsSync(archivo), true)
})

test('varias preguntas en una sola respuesta', async t => {
  const questions = [
    { question: '¿Qué acabado?', header: 'Acabado', multiSelect: false, options: [{ label: 'Mate', description: 'Sin brillo' }, { label: 'Brillo', description: 'Refleja' }] },
    { question: '¿Qué fotos?', header: 'Fotos', multiSelect: true, options: [{ label: 'General', description: 'De lejos' }, { label: 'Cerca', description: 'Detalle' }] },
  ]
  const { b, hud, p } = await pedirPermiso(t, [[H('AskUserQuestion', { questions })], [T('Entendido.')]])
  assert.equal(p.kind, 'question')
  assert.equal(p.input.questions[0].options[0].description, 'Sin brillo')
  await hud.responder(p.id, { action: 'answer', answers: { '¿Qué acabado?': 'Mate', '¿Qué fotos?': 'General, Cerca' } })
  await hud.hasta(reposo('proyecto'), 'el final')
  const leido = ultimoResultado(b)
  assert.match(leido, /¿Qué acabado\?[^,]*Mate/)
  assert.match(leido, /General, Cerca/)
})

/* Dónde le pide Claude que escriba el plan. En Windows, con las barras al revés */
const textos = v => typeof v === 'string' ? [v] : v && typeof v === 'object' ? Object.values(v).flatMap(textos) : []
const rutaDelPlan = cuerpo => textos(cuerpo).join('\n').match(/[^\s"'`]*[\\/]plans[\\/][\w-]+\.md/)[0]

test('aprobar un plan', async t => {
  const b = await montar({ guiones: { plan: [
    cuerpo => [H('Write', { file_path: rutaDelPlan(cuerpo), content: '# Plan\n1. Hacer A' })],
    [H('ExitPlanMode')], [T('Sigo.')],
  ] } })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  b.abrirSesion({ opciones: { permissionMode: 'plan' } }).enviar('Planea [[guion:plan]]')
  const p = await hud.hasta(h => [...h.permisos.values()][0], 'el plan')
  assert.equal(p.kind, 'plan')
  assert.equal(p.input.plan, '# Plan\n1. Hacer A')
  await hud.responder(p.id, { action: 'once' })
  await hud.hasta(reposo('proyecto'), 'el final')
  assert.match(JSON.stringify(b.peticiones.filter(x => x.guion).at(-1).mensajes), /approved your plan/)
})

test('un mensaje a mitad del trabajo entra en el mismo turno', async t => {
  const b = await montar({ guiones: { lento: [[H('Bash', { command: 'echo 1' })], [espera(700), H('Bash', { command: 'echo 2' })], [T('Fin.')]] } })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  b.abrirSesion().enviar('Trabaja [[guion:lento]]')
  const v = await hud.hasta(h => { const s = h.sesion('proyecto'); return s?.tools?.length && s }, 'el trabajo en marcha')
  const { id } = await hud.enviar(v.id, 'Usa mejor la textura mate')
  await hud.hasta(h => h.historia.some(m => m.type === 'message' && m.id === id && m.status === 'queued'), 'mensaje en cola', 2000)
  await hud.hasta(h => h.historia.some(m => m.type === 'message' && m.id === id && m.status === 'delivered'), 'mensaje entregado')
  await hud.hasta(reposo('proyecto'), 'el final')
  assert.match(JSON.stringify(b.peticiones.filter(p => p.guion === 'lento').at(-1).mensajes), /Usa mejor la textura mate/)
})

test('un mensaje con Claude en reposo empieza un turno', async t => {
  const b = await montar({ guiones: { uno: [[T('Hola.')]], otro: [[T('Recibido desde Steerbar.')]] } })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  b.abrirSesion().enviar('Hola [[guion:uno]]')
  const v = await hud.hasta(reposo('proyecto'), 'el primer turno')
  await hud.enviar(v.id, 'Sigue [[guion:otro]]')
  await hud.hasta(h => h.sesion('proyecto').final?.text === 'Recibido desde Steerbar.', 'el segundo turno')
})

test('después de parar a Claude, el mensaje no se pierde en silencio', async t => {
  const b = await montar({ guiones: { lento: [[T('Empiezo.'), espera(5000), T('Sigo.')]] } })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  const s = b.abrirSesion()
  s.enviar('Trabaja [[guion:lento]]')
  const v = await hud.hasta(h => h.texto(h.sesion('proyecto')?.id).includes('Empiezo') && h.sesion('proyecto'), 'el texto')
  await s.q.interrupt()
  await hud.hasta(h => h.sesion('proyecto').turn.reason === 'aborted' && h.sesion('proyecto').status === 'idle', 'la parada')
  const { id } = await hud.enviar(v.id, 'Sigue por aquí')
  const m = await hud.hasta(h => h.historia.find(x => x.type === 'message' && x.id === id && x.status === 'refused'), 'el rechazo')
  assert.match(m.reason, /stopped/)
})

test('un subagente también puede pedir permiso', async t => {
  const b = await montar({ guiones: {
    padre: [[H('Agent', { description: 'Crear archivo', prompt: 'Créalo [[guion:hijo]]', subagent_type: 'general-purpose' })], [T('Vale.')], [T('Fin.')]],
    hijo: [[H('Bash', crear)], [T('Creado.')]],
  } })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  const s = b.abrirSesion()
  s.enviar('Delega [[guion:padre]]')
  const p = await hud.hasta(h => [...h.permisos.values()][0], 'el permiso del subagente')
  const agente = await hud.hasta(h => h.sesion('proyecto').agents.find(a => a.id === p.agent), 'el subagente')
  assert.equal(agente.name, 'Crear archivo')
  await hud.responder(p.id, { action: 'once' })
  await hud.hasta(reposo('proyecto'), 'el final')
  assert.equal(fs.existsSync(path.join(s.cwd, 'prueba.txt')), true)
})
