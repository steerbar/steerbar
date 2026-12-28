// ChatGPT de punta a punta: el Codex de verdad que lleva dentro la aplicación, el núcleo y la interfaz
import { test, before, after } from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { montar } from './banco.mjs'
import { abrirChatGPT, hayCodex } from './chatgpt-simulado.mjs'

const { chromium } = await import(process.env.STEERBAR_PLAYWRIGHT ?? 'playwright')
const opciones = { skip: !hayCodex && 'falta Codex: npm install' }
let navegador
before(async () => { navegador = await chromium.launch({ executablePath: process.env.STEERBAR_CHROMIUM }) })
after(() => navegador?.close())

// En Windows, Codex trabaja con PowerShell
const CONSOLA = process.platform === 'win32' ? 'PowerShell' : 'Bash', crear = process.platform === 'win32' ? 'New-Item' : 'touch'
const plan = (...hechos) => `plan: [${['Mirar', 'Escribir'].map((p, i) => `{ step: "${p}", status: "${hechos[i]}" }`)}]`
const ejecuta = (cmd, mas = '') => `const r = await tools.exec_command({ cmd: ${JSON.stringify(cmd)}${mas} }); text(r.output)`

async function abrir(t, guiones, { avisos, ...mas } = {}) {
  const b = await montar({ guiones: [] })
  const casa = path.join(b.casa, '.codex'), cwd = path.join(b.base, 'juego')
  fs.mkdirSync(cwd)
  fs.mkdirSync(path.join(casa, 'sessions'), { recursive: true })
  if (avisos) fs.writeFileSync(path.join(casa, 'hooks.json'), JSON.stringify(avisos))
  const hud = await b.abrirHud()
  const pagina = await navegador.newPage({ viewport: { width: 494, height: 800 } }), fallos = []
  pagina.on('pageerror', e => fallos.push(e.message))
  pagina.on('console', m => { if (m.type() === 'error') fallos.push(m.text()) })
  const chat = await abrirChatGPT({ casa, cwd, guiones, ...mas })
  t.after(async () => {
    if (process.env.FOTOS) await pagina.screenshot({ path: path.join(process.env.FOTOS, t.name.replace(/\W+/g, '-') + '.png') })
    await pagina.close()
    await chat.cerrar()
    await b.desmontar()
    assert.deepEqual(fallos, [], 'la página no da errores')
  })
  await pagina.goto(`${hud.origin}/#${hud.clave}`)
  await pagina.locator('#face').hover()
  await pagina.locator('#chatgpt').click()
  const estado = () => pagina.locator('#status').getAttribute('title')
  return {
    b, hud, chat, pagina, casa,
    aviso: pagina.locator('#msg'),
    sesion: () => hud.sesiones.get(chat.id),
    trabajando: () => hud.hasta(() => hud.sesiones.get(chat.id).tools.some(x => !x.end), 'que se ponga con ello'),
    async escribir(texto) { await pagina.locator('#input').fill(texto); await pagina.keyboard.press('Enter') },
    async hasta(cual, ms = 20000) {
      const fin = Date.now() + ms
      while ((await estado()) !== cual) { if (Date.now() > fin) assert.fail(`sigue en «${await estado()}», no «${cual}»`); await pagina.waitForTimeout(50) }
    },
  }
}

test('ChatGPT se ve en directo como Claude', opciones, async t => {
  const { hud, chat, sesion, pagina, hasta } = await abrir(t, {
    'haz la nota': [
      { di: 'Primero miro.', programa: `await tools.update_plan({ ${plan('in_progress', 'pending')} }); ${ejecuta('cat uno.txt;\n  sleep 1.5')}` },
      { di: 'Ahora escribo.', programa: `await tools.update_plan({ ${plan('completed', 'in_progress')} }); await tools.apply_patch("*** Begin Patch\\n*** Add File: nota.txt\\n+uno\\n+dos\\n*** End Patch")` },
      { programa: ejecuta('exit 3') },
    ],
  })
  await chat.decir('haz la nota')
  await hud.hasta(() => sesion()?.tools?.some(x => x.input.command === 'cat uno.txt; sleep 1.5' && x.status === 'running'), 'el comando en marcha')
  assert.deepEqual(sesion().tasks.map(x => [x.subject, x.status]), [['Mirar', 'in_progress'], ['Escribir', 'pending']])
  await hud.hasta(() => hud.texto(chat.id) === 'Primero miro.', 'lo que dice')
  await pagina.locator('#tasks', { hasText: 'Mirar' }).waitFor()
  await hasta('Terminado')
  const s = sesion()
  assert.deepEqual(s.tools.map(x => [x.name, x.status]), [[CONSOLA, 'ok'], ['Write', 'ok'], [CONSOLA, 'error']])
  assert.deepEqual([s.app, s.project, s.title, s.model, s.final.text], ['chatgpt', 'juego', 'haz la nota', 'gpt-6.2-sol', 'Hecho: **todo listo**.'])
  assert.deepEqual(s.limits.map(l => [l.kind, l.percentUsed]), [['five_hour', 20], ['seven_day', 41]])
  const { turns, tools, failed, streak, files, added, tokens, working } = await hud.pedir('/ui/score', { session: chat.id })
  assert.deepEqual({ turns, tools, failed, streak, files, added, tokens }, { turns: 1, tools: { [CONSOLA]: 2, Write: 1 }, failed: 1, streak: 2, files: 1, added: 2, tokens: 240 })
  assert.ok(working > 1500, `ha trabajado ${working} ms`)
})

test('ChatGPT lee lo que le escribes y sabes cuándo', opciones, async t => {
  const { chat, pagina, aviso, escribir, hasta, trabajando } = await abrir(t, {
    'necesito un dato': [{ di: 'Me falta algo.', llama: ['functions', 'request_user_input_async', { questions: [{ title: '¿En qué idioma?', options: ['Español', 'Inglés'] }] }] }],
    'tarda': [{ programa: ejecuta('sleep 3') }],
  })
  await chat.decir('necesito un dato')
  await aviso.filter({ hasText: '¿En qué idioma?' }).waitFor()
  await pagina.waitForTimeout(600)
  await aviso.getByText('Inglés').click()
  await aviso.filter({ hasText: 'Entregado' }).waitFor({ timeout: 20000 })
  assert.match(chat.leido().at(-1), /Inglés/)
  await hasta('Terminado')

  await chat.decir('tarda')
  await trabajando()
  await escribir('y luego esto')
  await aviso.filter({ hasText: 'cuando acabe este turno' }).waitFor()
  await aviso.filter({ hasText: 'Entregado' }).waitFor({ timeout: 25000 })
  assert.equal(chat.leido().at(-1), 'y luego esto')
  await hasta('Terminado')

  const turno = await chat.decir('tarda')
  await trabajando()
  await chat.parar(turno)
  await hasta('Parado')
  await escribir('sigue')
  await aviso.filter({ hasText: 'No enviado' }).waitFor()
  assert.equal(await pagina.locator('#input').inputValue(), 'sigue', 'lo que no llega no se pierde')
})

test('los permisos de ChatGPT se contestan aquí si tú quieres', opciones, async t => {
  const ajeno = { type: 'command', command: 'exit 0' }
  const { b, chat, pagina, casa, aviso, hasta, escribir } = await abrir(t, {
    'crea fuera': [{ programa: ejecuta(crear + ' ../fuera.txt', ', sandbox_permissions: "require_escalated", justification: "Quiero crear fuera"') }],
  }, { avisos: { hooks: { PermissionRequest: [{ hooks: [ajeno] }] } } })
  const panel = pagina.locator('#scroll'), leer = () => JSON.parse(fs.readFileSync(path.join(casa, 'hooks.json'), 'utf8')).hooks.PermissionRequest
  await pagina.locator('#add').click()
  await panel.getByText('Contestar aquí sus permisos').click()
  await panel.getByText('falta un clic tuyo').waitFor()
  assert.deepEqual([leer().length, leer()[0].hooks[0]], [2, ajeno])
  await chat.aprobarAvisos()
  await panel.getByText('se contestan aquí o en ChatGPT').waitFor()
  await pagina.locator('#close').click()

  const fuera = path.join(b.base, 'fuera.txt')
  await chat.decir('crea fuera')
  await aviso.filter({ hasText: 'Quiero crear fuera' }).filter({ hasText: crear + ' ../fuera.txt' }).waitFor()
  await hasta('Necesita tu permiso')
  await pagina.waitForTimeout(600)
  if (process.env.FOTOS) await pagina.screenshot({ path: path.join(process.env.FOTOS, 'permiso-de-chatgpt.png') })
  await pagina.locator('.acts button', { hasText: 'Permitir' }).click()
  await hasta('Terminado')
  assert.ok(fs.existsSync(fuera), 'ha podido crearlo')

  fs.rmSync(fuera)
  await aviso.waitFor({ state: 'hidden' })      // el «Permitido» de antes
  await chat.decir('crea fuera')
  await aviso.filter({ hasText: 'Quiero crear fuera' }).waitFor()
  await escribir('mejor dentro')
  await hasta('Terminado')
  assert.ok(!fs.existsSync(fuera))
  await aviso.filter({ hasText: 'Quiero crear fuera' }).waitFor({ state: 'hidden' })
  assert.deepEqual(chat.pedidos, [], 'la aplicación no ha tenido que preguntar')

  await chat.decir('crea fuera')
  await aviso.filter({ hasText: 'Quiero crear fuera' }).waitFor()
  await pagina.waitForTimeout(600)
  await aviso.getByText('Contestar en ChatGPT').click()
  await hasta('Terminado')
  assert.equal(chat.pedidos.length, 1, 'pregunta la aplicación')

  await pagina.locator('#add').click()
  await pagina.waitForTimeout(600)              // cuando un aviso se va, los botones esperan medio segundo
  await panel.getByText('Contestarlos solo en ChatGPT').click()
  await panel.getByText('Contestar aquí sus permisos').waitFor()
  assert.deepEqual(leer(), [{ hooks: [ajeno] }])
})

test('el plan de ChatGPT sale si se lo activas desde aquí', opciones, async t => {
  const { chat, pagina, casa, hasta } = await abrir(t, {
    'haz la nota': [{ programa: `await tools.update_plan({ ${plan('in_progress', 'pending')} }); ${ejecuta('sleep 1')}` }],
  }, { conPlan: false })
  const config = path.join(casa, 'config.toml'), antes = fs.readFileSync(config, 'utf8'), panel = pagina.locator('#scroll')
  await pagina.locator('#add').click()
  await panel.getByText('Activar su plan').click()
  await panel.getByText('Cuando haga un plan').waitFor()
  await pagina.locator('#close').click()
  await chat.nueva()
  await chat.decir('haz la nota')
  await pagina.locator('#tasks', { hasText: 'Mirar' }).waitFor()
  await hasta('Terminado')

  await pagina.locator('#add').click()
  await pagina.waitForTimeout(600)
  await panel.getByText('Dejar de apuntar su plan').click()
  await panel.getByText('Activar su plan').waitFor()
  assert.equal(fs.readFileSync(config, 'utf8'), antes, 'sus ajustes quedan como estaban')
})

test('una pregunta que solo se contesta en ChatGPT se lee entera', opciones, async t => {
  let contestar
  const { chat, pagina, aviso, hasta } = await abrir(t, {
    'pregúntame': [{ llama: ['functions', 'request_user_input', { questions: [{ id: 'color', header: 'Color', question: '¿De qué color la hago?', options: [{ label: 'Rojo', description: 'Se ve más' }, { label: 'Azul', description: 'Descansa' }] }] }] }],
  }, { alPedir: () => new Promise(r => { contestar = r }) })
  await chat.decir('pregúntame', { collaborationMode: { mode: 'plan', settings: { model: 'gpt-6.2-sol', reasoning_effort: null, developer_instructions: null } } })
  await aviso.filter({ hasText: 'Contéstale en ChatGPT' }).filter({ hasText: '¿De qué color la hago?' }).filter({ hasText: 'Azul' }).waitFor()
  if (process.env.FOTOS) await pagina.screenshot({ path: path.join(process.env.FOTOS, 'pregunta-fuera.png') })
  contestar({ answers: { color: { answers: ['Azul'] } } })
  await aviso.waitFor({ state: 'hidden' })
  await hasta('Terminado')
})
