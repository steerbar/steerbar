// Varias sesiones a la vez: cada cosa en su sitio
import { test } from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { montar, T, H, espera } from './banco.mjs'

test('dos sesiones a la vez no se mezclan', async t => {
  const b = await montar({ guiones: {
    a: [[T('Soy la sesión A, preparo texturas.'), H('Bash', { command: 'touch a.txt' })], [espera(400), T('A terminada.')]],
    b: [[T('Soy la sesión B, mido la luz.'), H('Bash', { command: 'touch b.txt' })], [espera(400), T('B terminada.')]],
    extra: [[T('B ha leído el mensaje.')]],
  }, ritmo: 20 })
  t.after(b.desmontar)
  const hud = await b.abrirHud()
  const a = b.abrirSesion({ proyecto: 'Texturas' }), c = b.abrirSesion({ proyecto: 'Luces' })
  a.enviar('Uno [[guion:a]]')
  c.enviar('Dos [[guion:b]]')
  await hud.hasta(h => h.permisos.size === 2, 'un permiso de cada sesión')
  const [sa, sb] = [hud.sesion('Texturas'), hud.sesion('Luces')]
  assert.equal(hud.texto(sa.id), 'Soy la sesión A, preparo texturas.')
  assert.equal(hud.texto(sb.id), 'Soy la sesión B, mido la luz.')
  const de = id => [...hud.permisos.values()].find(p => p.session === id)
  assert.equal(de(sa.id).input.command, 'touch a.txt')
  assert.equal(de(sb.id).input.command, 'touch b.txt')

  await hud.responder(de(sa.id).id, { action: 'once' })
  await hud.responder(de(sb.id).id, { action: 'deny', text: 'Mejor no' })
  const fin = p => h => h.sesion(p).status === 'idle' && h.sesion(p).turn.end
  await hud.hasta(fin('Texturas'), 'el final de A')
  await hud.hasta(fin('Luces'), 'el final de B')
  assert.equal(fs.existsSync(path.join(a.cwd, 'a.txt')), true, 'A tenía permiso')
  assert.equal(fs.existsSync(path.join(c.cwd, 'b.txt')), false, 'B no')
  assert.equal(hud.sesion('Texturas').final.text, 'A terminada.')
  assert.equal(hud.sesion('Luces').final.text, 'B terminada.')

  await hud.enviar(sb.id, 'Solo para B [[guion:extra]]')
  await hud.hasta(h => h.sesion('Luces').final.text === 'B ha leído el mensaje.', 'la respuesta de B')
  assert.equal(hud.sesion('Texturas').final.text, 'A terminada.')
})
