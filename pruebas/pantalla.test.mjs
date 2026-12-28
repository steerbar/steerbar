// Mientras Claude mira la pantalla o mueve el ratón, Steerbar tiene que estar apartado
import { test } from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import http from 'node:http'
import path from 'node:path'
import { montar, T, H, espera } from './banco.mjs'
import { herramientasDeLaApp } from './anfitrion.mjs'

test('se aparta antes de cada captura o clic y vuelve después', async t => {
  const pasos = []
  // Un Steerbar de mentira que solo apunta en qué orden le llegan las cosas
  const hud = http.createServer(async (req, res) => {
    let cuerpo = ''
    for await (const trozo of req) cuerpo += trozo
    if (req.url === '/plugin/inbox') await new Promise(r => setTimeout(r, 1000))
    if (req.url === '/plugin/aside') {
      const { on } = JSON.parse(cuerpo)
      await new Promise(r => setTimeout(r, 80))
      pasos.push(on ? 'apartarse' : 'volver')
    }
    res.end(req.url === '/plugin/inbox' ? '{"commands":[]}' : '{}')
  })
  await new Promise(r => hud.listen(0, '127.0.0.1', r))
  const b = await montar({ guiones: { pantalla: [
    [H('mcp__computer-use__request_access', { apps: [{ displayName: 'GTA' }] })],
    [H('mcp__computer-use__screenshot')],
    [espera(200), H('mcp__computer-use__left_click', { coordinate: [1, 2] })],
    [espera(200), T('Hecho.')],
  ] } })
  t.after(async () => { await b.desmontar(); hud.closeAllConnections(); hud.close() })
  fs.mkdirSync(b.datos, { recursive: true })
  fs.writeFileSync(path.join(b.datos, 'conexion.json'), JSON.stringify({ port: hud.address().port, token: 'x', pid: 1 }))
  const s = b.abrirSesion({ opciones: { mcpServers: herramientasDeLaApp(async n => { pasos.push(n) }), allowedTools: ['mcp__computer-use'] } })
  s.enviar('Mira [[guion:pantalla]]')
  await s.hasta(x => x.resultados().length, 15000, 'el final')
  assert.deepEqual(pasos, ['request_access', 'apartarse', 'screenshot', 'volver', 'apartarse', 'left_click', 'volver'])
})
