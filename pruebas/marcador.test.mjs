// El marcador de una sesión, contado desde la transcripción que escribe Claude Code de verdad
import assert from 'node:assert/strict'
import test from 'node:test'
import { montar, T, H } from './banco.mjs'

test('el marcador cuenta turnos, acciones, archivos, permisos y subagentes', async t => {
  let base = ''
  const archivo = () => base + '/proyecto/a.txt'
  const b = await montar({
    guiones: {
      primera: [
        () => [T('Empiezo.'), H('Write', { file_path: archivo(), content: 'uno\ndos\ntres\n' }), { tokens: 120 }],
        () => [H('Edit', { file_path: archivo(), old_string: 'dos', new_string: 'DOS\ncuatro' }), { tokens: 60 }],
        () => [H('Read', { file_path: archivo() })],
        [H('Bash', { command: 'false', description: 'Fallar' })],
        [H('Agent', { description: 'Mirar', prompt: 'Mira [[guion:ayuda]]', subagent_type: 'general-purpose' })],
        [T('Hecho.'), { tokens: 200 }],
      ],
      ayuda: [[H('Bash', { command: 'echo hola' })], [T('Visto.')]],
      segunda: [[H('Bash', { command: 'touch b.txt' })], [T('Fin.')]],
    },
  })
  t.after(() => b.desmontar())
  base = b.base
  const hud = await b.abrirHud()
  const s = b.abrirSesion()
  const contestar = setInterval(() => {
    for (const p of hud.permisos.values()) hud.responder(p.id, { action: p.input.command?.startsWith('touch') ? 'deny' : 'once' })
  }, 50)
  t.after(() => clearInterval(contestar))
  s.enviar('Primera [[guion:primera]]')
  const { id } = await hud.hasta(h => h.sesion('proyecto'), 'la sesión')
  await hud.hasta(h => h.sesion('proyecto').final && h.sesion('proyecto').agents.every(a => a.end), 'que termine', 20000)
  s.enviar('Segunda [[guion:segunda]]')
  // Claude Code escribe la transcripción un poco después
  const marcador = () => hud.pedir('/ui/score', { session: id })
  let m = await marcador()
  for (let i = 0; i < 200 && !(m.denied && m.agents.tokens === 80); i++) { await new Promise(r => setTimeout(r, 50)); m = await marcador() }

  assert.equal(m.turns, 2)
  assert.deepEqual(m.tools, { Agent: 1, Bash: 2, Edit: 1, Read: 1, Write: 1 })
  assert.deepEqual([m.failed, m.streak, m.allowed, m.denied], [1, 3, 2, 1])
  assert.deepEqual([m.files, m.added, m.removed], [1, 5, 1])
  assert.deepEqual(m.agents, { count: 1, actions: 1, tokens: 80 })
  assert.ok(m.tokens >= 120 + 60 + 40 * 3 + 200 && m.tokens % 20 === 0, 'cada respuesta se cuenta una vez: ' + m.tokens)
  assert.ok(m.working > 0 && m.working <= m.to - m.from && m.longest <= m.working)
  assert.equal((await hud.pedir('/ui/score', { session: 'otra' })).estado, 404)
})
