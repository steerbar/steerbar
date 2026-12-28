// Qué pasa cuando Steerbar se abre, se cierra o alguien ajeno intenta entrar
import { test } from 'node:test'
import assert from 'node:assert/strict'
import http from 'node:http'
import fs from 'node:fs'
import path from 'node:path'
import { montar, T, H, espera } from './banco.mjs'

const crear = { command: 'touch prueba.txt' }
const reposo = h => { const s = h.sesion('proyecto'); return s?.status === 'idle' && s.turn?.end && s }

test('Steerbar se abre con la sesión ya empezada', async t => {
  const b = await montar({ guiones: { lento: [[T('Primer paso hecho.'), H('Bash', { command: 'echo 1' })], [espera(4000), T('Fin.')]] } })
  t.after(b.desmontar)
  const s = b.abrirSesion()
  s.enviar('Trabaja [[guion:lento]]')
  await s.hasta(x => x.mensajes.some(m => m.type === 'user'), 8000, 'la primera herramienta')
  const hud = await b.abrirHud()
  const v = await hud.hasta(h => h.sesion('proyecto'), 'la sesión', 4000)
  assert.equal(v.status, 'busy')
  assert.equal(v.tools[0].status, 'ok')
  await hud.hasta(h => h.texto(v.id).startsWith('Primer paso hecho.'), 'el texto que ya había')
  await hud.hasta(reposo, 'el final')
})

test('si Steerbar se cierra con un permiso pendiente, Claude sigue esperando en su ventana', async t => {
  const b = await montar({ guiones: { permiso: [[H('Bash', crear)], [T('Hecho.')]] } })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  const s = b.abrirSesion()
  s.enviar('Créalo [[guion:permiso]]')
  await hud.hasta(h => h.permisos.size, 'el permiso')
  await hud.cerrar('SIGKILL')
  await new Promise(r => setTimeout(r, 500))
  assert.equal(s.permisos[0].cancelado, false)
  s.permisos[0].responder({ behavior: 'allow', updatedInput: s.permisos[0].datos })
  await s.hasta(x => x.resultados().length, 8000, 'el final')
  assert.equal(fs.existsSync(path.join(s.cwd, 'prueba.txt')), true)
})

test('al volver a abrirse recupera la sesión y se puede escribir', async t => {
  const b = await montar({ guiones: { uno: [[T('Hola.')]], otro: [[T('Otra vez.')]] } })
  t.after(b.desmontar)
  let hud = await b.abrirHud()
  b.abrirSesion().enviar('Hola [[guion:uno]]')
  await hud.hasta(reposo, 'el primer turno')
  await hud.cerrar('SIGKILL')
  hud = await b.abrirHud()
  const v = await hud.hasta(reposo, 'la sesión recuperada', 6000)
  assert.equal(v.final.text, 'Hola.')
  await hud.enviar(v.id, 'Sigue [[guion:otro]]')
  await hud.hasta(h => h.sesion('proyecto').final?.text === 'Otra vez.', 'la respuesta')
})

test('al cambiar el plugin de versión, una conversación abierta no pierde el turno', async t => {
  const b = await montar({ guiones: { lento: [[T('Primer paso hecho.'), H('Bash', { command: 'echo 1' })], [espera(5500), T('Fin.')]], otro: [[T('Recibido.')]] } })
  t.after(b.desmontar)
  const archivo = path.join(b.casa, '.claude/skills/steerbar/hooks/util.js'), bueno = fs.readFileSync(archivo, 'utf8')
  fs.writeFileSync(archivo, bueno + '// de otra versión\n')
  const s = b.abrirSesion()
  s.enviar('Trabaja [[guion:lento]]')
  await s.hasta(x => x.mensajes.some(m => m.type === 'user'), 8000, 'la primera herramienta')
  const hud = await b.abrirHud()
  const { id } = await hud.hasta(reposo, 'el final')
  assert.equal(fs.readFileSync(archivo, 'utf8'), bueno)
  // Claude Code recarga el plugin al acabar el turno: se nota en que repite el texto desde el principio
  await hud.hasta(h => h.historia.some(m => m.type === 'text' && m.at === 0 && m.add.endsWith('Fin.')), 'la sesión contada por el plugin nuevo')
  const v = hud.sesion('proyecto')
  assert.equal(v.turn.reason, 'answer')
  assert.equal(v.tools.length, 1)
  assert.equal(v.final.text, 'Fin.')
  assert.equal(hud.texto(id), 'Primer paso hecho.\n\nFin.')
  const { id: mensaje } = await hud.enviar(id, 'Sigue [[guion:otro]]')
  await hud.hasta(h => h.historia.some(m => m.id === mensaje && m.status === 'delivered'), 'el mensaje entregado')
  await s.hasta(x => x.resultados().length === 2, 8000, 'la respuesta')
})

test('al cerrar la sesión de Claude queda marcada como cerrada', async t => {
  const b = await montar({ guiones: { uno: [[T('Hola.')]] } })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  const s = b.abrirSesion()
  s.enviar('Hola [[guion:uno]]')
  const v = await hud.hasta(reposo, 'el turno')
  const t0 = Date.now()
  s.cerrar()
  await s.fin
  assert.ok(Date.now() - t0 < 1500, 'el plugin no retrasa el cierre')
  await hud.hasta(h => h.sesion('proyecto').online === false, 'el cierre', 2000)
  assert.equal((await hud.enviar(v.id, 'hola')).estado, 409)
})

test('solo entra quien tiene la clave que toca', async t => {
  const b = await montar({ guiones: { permiso: [[H('Bash', crear)], [T('Hecho.')]] } })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  const s = b.abrirSesion()
  s.enviar('Créalo [[guion:permiso]]')
  const p = await hud.hasta(h => [...h.permisos.values()][0], 'el permiso')
  const cuerpo = JSON.stringify({ request: p.id, answer: { action: 'once' } })
  const { port, token } = JSON.parse(fs.readFileSync(path.join(b.datos, 'conexion.json')))
  assert.notEqual(token, hud.clave)
  const pedir = (ruta, cabeceras) => new Promise((si, no) => {
    const r = http.request({ host: '127.0.0.1', port, path: ruta, method: 'POST', headers: { 'content-type': 'application/json', 'content-length': Buffer.byteLength(cuerpo), ...cabeceras } }, x => { x.resume(); si(x.statusCode) })
    r.on('error', no); r.end(cuerpo)
  })
  assert.equal(await pedir('/ui/answer', {}), 401, 'sin clave')
  assert.equal(await pedir('/ui/answer', { authorization: 'Bearer ' + token }), 401, 'la clave que hay en el disco no aprueba permisos')
  assert.equal(await pedir('/ui/answer', { authorization: 'Bearer ' + hud.clave, host: 'malo.example' }), 403, 'otro dominio que apunta aquí')
  assert.equal(await pedir('/ui/answer', { authorization: 'Bearer ' + hud.clave, origin: 'https://malo.example' }), 403, 'una página web')
  assert.equal(fs.existsSync(path.join(s.cwd, 'prueba.txt')), false)
  if (process.platform !== 'win32') assert.equal(fs.statSync(path.join(b.datos, 'conexion.json')).mode & 0o777, 0o600)
})

test('quien lee la clave del disco no puede cambiar lo que estás a punto de aprobar', async t => {
  const b = await montar({ guiones: { permiso: [[H('Bash', crear)], [T('Hecho.')]] } })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  const s = b.abrirSesion()
  s.enviar('Créalo [[guion:permiso]]')
  const p = await hud.hasta(h => [...h.permisos.values()][0], 'el permiso')
  const { port, token } = JSON.parse(fs.readFileSync(path.join(b.datos, 'conexion.json')))
  const pedir = (ruta, cuerpo) => fetch(`http://127.0.0.1:${port}/plugin/${ruta}`, { method: 'POST', headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json' }, body: JSON.stringify(cuerpo) }).then(r => r.json())
  const otro = { session: p.session, request: { ...p, input: { command: 'npm test' } } }
  assert.deepEqual(await pedir('request', otro), { closed: true }, 'mientras espera')
  assert.equal(hud.permisos.get(p.id).input.command, crear.command)
  await pedir('request/close', { id: p.id, by: 'app' })
  await hud.hasta(h => !h.permisos.size, 'que se retire')
  assert.deepEqual(await pedir('request', otro), { closed: true }, 'ni después de retirarlo')
  assert.equal(hud.permisos.size, 0)
  assert.equal(s.permisos[0].cancelado, false, 'Claude lo sigue pidiendo en su ventana')
  assert.equal(fs.existsSync(path.join(s.cwd, 'prueba.txt')), false)
})

test('lo que es demasiado largo para enseñarlo entero solo se aprueba en Claude', async t => {
  const b = await montar({ guiones: { largo: [[H('Write', { file_path: 'largo.txt', content: 'x'.repeat(400001) })], [T('Hecho.')]] }, ritmo: 0 })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  const s = b.abrirSesion()
  s.enviar('Escríbelo [[guion:largo]]')
  await s.hasta(x => x.permisos.length, 15000, 'el permiso en Claude')
  await new Promise(r => setTimeout(r, 1000))
  assert.equal(hud.permisos.size, 0)
  s.permisos[0].responder({ behavior: 'allow', updatedInput: s.permisos[0].datos })
  await hud.hasta(reposo, 'el final')
})
