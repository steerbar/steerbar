// La interfaz en un navegador, con Claude Code de verdad detrás: lo que se ve y lo que se pulsa
import { test, before, after } from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { montar, T, H, espera } from './banco.mjs'
import { herramientasDeLaApp } from './anfitrion.mjs'

const { chromium } = await import(process.env.STEERBAR_PLAYWRIGHT ?? 'playwright')
let navegador
before(async () => { navegador = await chromium.launch({ executablePath: process.env.STEERBAR_CHROMIUM }) })
after(() => navegador?.close())

/* Hace creer a la página que está en la ventana de Steerbar, y apunta lo que le pide */
function fingirVentana() {
  const real = window.fetch
  window.ordenes = []
  // Los ajustes sobreviven a recargar. Sin decir nada, son los de alguien que ya la usaba
  const guardado = valor => { if (valor !== undefined) sessionStorage.setItem('ajustes', JSON.stringify(valor)); return JSON.parse(sessionStorage.getItem('ajustes') ?? '{}') }
  window.sitio = { edge: 0, up: false, left: -900, right: 1000 }   // la página está a 900 px del borde izquierdo de la pantalla
  window.fetch = async (url, opciones) => {
    if (url === '/ui/shell') {
      const orden = JSON.parse(opciones.body)
      window.ordenes.push(orden)
      if (orden.action === 'fix-position') {
        if (window.sinDisco) return new Response(JSON.stringify({ reason: 'No se ha podido guardar la posición fija.' }), { status: 400 })
        window.sitio.fixed = orden.fixed
        return new Response(JSON.stringify({ fixed: orden.fixed }))
      }
      if (orden.action === 'preferences') return new Response(JSON.stringify({ value: guardado(orden.value) }))
      return new Response(JSON.stringify(orden.action === 'where' || orden.action === 'settle' ? window.sitio : orden.action === 'key' && orden.on ? { key: 'Ctrl + º' } : {}))
    }
    if (url === '/ui/voice') {
      window.ordenes.push(JSON.parse(opciones.body))
      return new Response('{}')
    }
    const r = await real(url, opciones)
    if (url !== '/ui/events') return r
    const cambiar = new TransformStream({ transform: (texto, c) => c.enqueue(texto.replace('"shell":false', '"shell":true')) })
    return new Response(r.body.pipeThrough(new TextDecoderStream()).pipeThrough(cambiar).pipeThrough(new TextEncoderStream()), r)
  }
}

async function abrir(t, guiones, { ventana = false, estrena = false, plugin = true, voz, dpi = 1.5 } = {}) {
  const b = await montar({ guiones, ritmo: 15, plugin })
  if (voz) {
    fs.mkdirSync(b.datos, { recursive: true })
    fs.symlinkSync(process.env.STEERBAR_VOZ, path.join(b.datos, 'voz'), 'junction')
  }
  const hud = await b.abrirHud(voz && { STEERBAR_MICROFONO: voz, LD_LIBRARY_PATH: process.env.STEERBAR_VOZ })
  const pagina = await navegador.newPage({ viewport: { width: 460, height: 800 }, deviceScaleFactor: dpi })
  const fallos = []
  pagina.on('pageerror', e => fallos.push(e.message))
  pagina.on('console', m => { if (m.type() === 'error') fallos.push(m.text()) })
  t.after(async () => {
    if (process.env.FOTOS) await pagina.screenshot({ path: path.join(process.env.FOTOS, t.name.replace(/\W+/g, '-') + '.png') })
    await pagina.close()
    await b.desmontar()
    assert.deepEqual(fallos, [], 'la página no da errores')
  })
  if (ventana) await pagina.addInitScript(fingirVentana)
  if (estrena) await pagina.addInitScript(() => sessionStorage.getItem('ajustes') ?? sessionStorage.setItem('ajustes', 'null'))
  await pagina.goto(`${hud.origin}/#${hud.clave}`)
  /* Empieza solo con la cara: se pasa el ratón y se clica Claude para que la ventana se quede abierta */
  if (!estrena) {
    await pagina.locator('#stage').hover()
    await pagina.waitForTimeout(200)
    await pagina.locator('#claude').click()
    await pagina.waitForTimeout(200)
  }
  const ui = {
    b, hud, pagina,
    boton: texto => pagina.locator('.acts button', { hasText: texto }),
    // Los avisos duermen medio segundo para que nadie responda sin querer
    async pulsar(texto) { await ui.boton(texto).waitFor(); await pagina.waitForTimeout(600); await ui.boton(texto).click() },
    async elegir(texto) { const b = pagina.locator('.option', { hasText: texto }); await b.waitFor(); await pagina.waitForTimeout(600); await b.click() },
    ve: (sitio, texto) => pagina.locator(sitio, { hasText: texto }).waitFor({ timeout: 8000 }),
    async escribir(texto) { await pagina.locator('#core').hover(); await pagina.locator('#input').fill(texto); await pagina.keyboard.press('Enter') },
  }
  return ui
}
const permiso = (command, fin = 'Hecho.') => [[H('Bash', { command })], [T(fin)]]

test('la primera vez salen los primeros pasos, y no vuelven cuando se terminan', async t => {
  const ui = await abrir(t, () => [], { ventana: true, estrena: true, plugin: false })
  const pulsa = texto => ui.pagina.locator('#detail button', { hasText: texto }).first().click()
  await ui.ve('#heading', 'Primeros pasos · 1 de 4')
  await pulsa('Conectar Claude')
  await ui.ve('#detail', 'Conectado. Abre una conversación nueva')
  await pulsa('Siguiente')
  await ui.ve('#heading', '2 de 4')
  // Cerrarlos a medias no es terminarlos
  await ui.pagina.locator('#close').click()
  await ui.pagina.reload()
  await ui.ve('#heading', '1 de 4')
  await pulsa('Siguiente')
  await pulsa('Siguiente')
  await pulsa('Clara')
  await ui.pagina.locator('#detail.skinned').waitFor()
  await pulsa('Amplio')
  await pulsa('Siguiente')
  await ui.ve('#detail', 'Buscar versiones nuevas')
  await pulsa('Empezar')
  await ui.pagina.locator('#detail').waitFor({ state: 'hidden' })
  await ui.pagina.reload()
  await ui.pagina.waitForFunction(() => settingsLoaded)
  assert.deepEqual(await ui.pagina.evaluate(() => [panel, preferences.welcomed, preferences.width, addons.chosen]), ['', true, 400, 'steerbar/clara'])
})

test('texto en vivo, acciones y final', async t => {
  const ui = await abrir(t, { uno: [[T('Estoy preparando los materiales reflectantes del tablero.'), H('Bash', { command: 'echo hola' })], [espera(400), T('El tablero está listo.')]] })
  await ui.ve('#msg', 'Escribe algo en la pestaña Code')
  ui.b.abrirSesion({ proyecto: 'TallerRopa' }).enviar('Prepara el tablero [[guion:uno]]')
  await ui.ve('#project', 'TallerRopa')
  await ui.ve('#said', 'Estoy preparando los materiales')
  await ui.ve('#tasks', 'echo hola')
  await ui.ve('#heading', 'Listo')
  await ui.ve('#detail', 'El tablero está listo.')
  await ui.pagina.locator('#said').waitFor({ state: 'hidden', timeout: 1500 })
  await ui.ve('#status', 'Terminado')
  await ui.pagina.locator('#close').click()
  await ui.pagina.locator('#usage').hover()
  await ui.pagina.locator('#final').click()
  await ui.ve('#detail', 'El tablero está listo.')
  assert.equal(await ui.pagina.evaluate(() => location.href.includes('#')), false, 'la clave no se queda a la vista')
})

test('clicar una fila de la lista enseña el detalle del paso', async t => {
  const ui = await abrir(t, { uno: [[T('Estoy preparando los materiales.'), H('Bash', { command: 'echo hola' })], [T('Listo.')]] })
  ui.b.abrirSesion().enviar('Prepara [[guion:uno]]')
  await ui.ve('#tasks', 'echo hola')
  await ui.pagina.waitForTimeout(600)
  await ui.pagina.locator('#tasks li', { hasText: 'echo hola' }).click()
  await ui.ve('#detail', 'echo hola')
  assert.equal(await ui.pagina.locator('#detail .cmd').textContent(), 'echo hola')
})

test('permitir desde el botón y esperar la confirmación', async t => {
  const ui = await abrir(t, { p: permiso('touch prueba.txt') })
  const s = ui.b.abrirSesion()
  s.enviar('Créalo [[guion:p]]')
  // Nada más aparecer, sin esperar a que la tarjeta deje de moverse
  await ui.pagina.waitForFunction(() => { const yes = document.querySelector('.acts .yes'); yes?.click(); return yes })
  assert.equal(ui.hud.permisos.size, 1, 'un clic demasiado rápido no cuenta')
  await ui.pulsar('Permitir')
  await ui.ve('.cover', 'Permitido')
  await ui.hud.hasta(h => h.sesion('proyecto').status === 'idle', 'el final')
  assert.equal(fs.existsSync(path.join(s.cwd, 'prueba.txt')), true)
})

test('«Siempre» enseña la regla y hay que mantenerlo pulsado', async t => {
  const ui = await abrir(t, { p: [...permiso('touch prueba.txt').slice(0, 1), ...permiso('touch prueba.txt')] })
  const s = ui.b.abrirSesion()
  s.enviar('Créalo [[guion:p]]')
  await ui.ve('#msg', 'Bash(touch prueba.txt)')
  await ui.pulsar('Siempre')
  await ui.pagina.waitForTimeout(400)
  await ui.boton('Siempre').click({ delay: 500 })
  await ui.pagina.waitForTimeout(400)
  assert.equal(ui.hud.permisos.size, 1, 'si lo sueltas antes, no cuenta')
  await ui.boton('Siempre').click({ delay: 1100 })
  await ui.hud.hasta(h => h.sesion('proyecto').status === 'idle', 'el final')
  assert.equal(s.permisos.length, 1)
})

test('escribir mientras hay un permiso lo deniega con esa indicación', async t => {
  const ui = await abrir(t, { p: permiso('touch prueba.txt') })
  ui.b.abrirSesion().enviar('Créalo [[guion:p]]')
  await ui.boton('Denegar').waitFor()
  assert.equal(await ui.pagina.locator('#input').getAttribute('placeholder'), 'Deniega y di qué hacer…')
  await ui.escribir('Llámalo ensayo.txt')
  await ui.ve('.cover', 'Denegado')
  await ui.hud.hasta(h => h.sesion('proyecto').status === 'idle', 'el final')
  assert.match(JSON.stringify(ui.b.peticiones.filter(p => p.guion).at(-1).mensajes), /Llámalo ensayo\.txt/)
})

test('un permiso que llega mientras escribes no se queda con tu mensaje', async t => {
  const ui = await abrir(t, { p: [[T('Voy.'), H('Bash', { command: 'echo 1' })], [espera(1500), H('Bash', { command: 'touch prueba.txt' })], [T('Fin.')]] })
  ui.b.abrirSesion().enviar('Créalo [[guion:p]]')
  await ui.ve('#tasks', 'echo 1')
  await ui.pagina.locator('#core').hover()
  await ui.pagina.locator('#input').pressSequentially('Usa la mate')
  await ui.ve('.cmd', 'touch prueba.txt')
  await ui.pagina.keyboard.press('Enter')
  await ui.ve('#msg', 'touch prueba.txt')
  assert.equal(ui.hud.permisos.size, 1, 'el permiso sigue esperando')
  await ui.pulsar('Permitir')
  await ui.hud.hasta(h => h.sesion('proyecto').status === 'idle', 'el final')
  assert.match(JSON.stringify(ui.b.peticiones.filter(p => p.guion).at(-1).mensajes), /sent a new message[^"]*Usa la mate/)
})

test('dos preguntas seguidas, una de varias opciones, y un aviso a mitad no las borra', async t => {
  const questions = [
    { question: '¿Qué fotos?', header: 'Fotos', multiSelect: true, options: [{ label: 'General', description: 'De lejos' }, { label: 'Cerca', description: 'Detalle' }, { label: 'Noche', description: 'Con luna' }] },
    { question: '¿Qué acabado?', header: 'Acabado', multiSelect: false, options: [{ label: 'Mate', description: 'Sin brillo' }, { label: 'Brillo', description: 'Refleja' }] },
  ]
  const ui = await abrir(t, { q: [[H('AskUserQuestion', { questions })], [T('Entendido.')]], p: permiso('touch b.txt') })
  ui.b.abrirSesion({ proyecto: 'A' }).enviar('Pregunta [[guion:q]]')
  await ui.ve('#msg', '1 de 2')
  await ui.elegir('General')
  await ui.elegir('Noche')
  ui.b.abrirSesion({ proyecto: 'B' }).enviar('Permiso [[guion:p]]')
  await ui.ve('.cmd', 'touch b.txt')
  await ui.ve('#msg', '1 de 2')
  await ui.pulsar('Denegar')
  await ui.ve('#msg', '¿Qué fotos?')
  await ui.pagina.waitForTimeout(600)
  assert.equal(await ui.pagina.locator('.option.picked').count(), 2, 'lo elegido sigue marcado')
  await ui.pagina.locator('.next').click()
  await ui.ve('#msg', '2 de 2')
  await ui.escribir('Satinado')
  await ui.hud.hasta(h => h.sesion('A').status === 'idle' && h.sesion('A').final, 'el final de A')
  const leido = JSON.stringify(ui.b.peticiones.filter(p => p.guion === 'q').at(-1).mensajes.at(-1))
  assert.match(leido, /General, Noche/)
  assert.match(leido, /Satinado/)
})

test('dos sesiones: el aviso dice de cuál es y el mensaje va a la que se ve', async t => {
  const ui = await abrir(t, { a: [[T('Trabajo en las texturas.')]], b: permiso('touch luz.txt', 'Luz medida.'), extra: [[T('Mensaje leído.')]] })
  ui.b.abrirSesion({ proyecto: 'Texturas' }).enviar('Uno [[guion:a]]')
  await ui.ve('#heading', 'Listo')
  await ui.pagina.locator('#close').click()
  ui.b.abrirSesion({ proyecto: 'Luces' }).enviar('Dos [[guion:b]]')
  await ui.ve('#project', 'Luces')
  await ui.pulsar('Permitir')
  await ui.hud.hasta(h => h.sesion('Luces').status === 'idle', 'el final de Luces')
  await ui.pagina.locator('#project').click()
  await ui.pagina.waitForTimeout(650)
  await ui.pagina.locator('#detail button', { hasText: 'Texturas' }).click()
  await ui.ve('#project', 'Texturas')
  await ui.escribir('Para Texturas [[guion:extra]]')
  await ui.hud.hasta(h => h.sesion('Texturas').final?.text === 'Mensaje leído.', 'la respuesta')
  assert.equal(ui.hud.sesion('Luces').final.text, 'Luz medida.')
})

test('el mensaje que mandas solo se ve en su conversación, hasta que le llega', async t => {
  const ui = await abrir(t, { a: [[T('Trabajo en las texturas.')]], b: [[T('Mido la luz.'), espera(6000), T('Ya está.')]] })
  ui.b.abrirSesion({ proyecto: 'Texturas' }).enviar('Uno [[guion:a]]')
  await ui.ve('#heading', 'Listo')
  await ui.pagina.locator('#close').click()
  ui.b.abrirSesion({ proyecto: 'Luces' }).enviar('Dos [[guion:b]]')
  await ui.ve('#project', 'Luces')
  const pestana = texto => ui.pagina.locator('.tab .look', { hasText: texto })
  await pestana('Luces').waitFor()
  await ui.escribir('Más cálida')
  await ui.ve('#msg .bubble', 'Más cálida')
  await pestana('Texturas').click()
  await ui.ve('#project', 'Texturas')
  await ui.pagina.locator('#msg .bubble').waitFor({ state: 'hidden', timeout: 1500 })      // en la otra no se ve
  await pestana('Luces').click()
  await ui.ve('#msg .bubble', 'Más cálida')
})

test('lo que escribe el agente nunca se interpreta como código', async t => {
  const malo = '<img src=x onerror="window.colado=1"><script>window.colado=1</script>'
  const ui = await abrir(t, { x: [[T(malo), H('Bash', { command: `touch x # ${malo}`, description: malo })], [T(malo)]] })
  ui.b.abrirSesion().enviar(`${malo} [[guion:x]]`)
  await ui.ve('.cmd', 'onerror')
  await ui.pulsar('Permitir')
  await ui.hud.hasta(h => h.sesion('proyecto').status === 'idle', 'el final')
  for (const boton of ['#final', '#project', '#agents', '#usage', '#shots']) {
    await ui.pagina.locator('#core').hover()
    if (['#final', '#agents'].includes(boton)) await ui.pagina.locator('#usage').hover()
    await ui.pagina.locator(boton).click()
  }
  assert.equal(await ui.pagina.evaluate(() => window.colado), undefined)
})

test('si paras a Claude, el mensaje vuelve al cuadro de texto', async t => {
  const ui = await abrir(t, { lento: [[T('Empiezo.'), espera(6000), T('Sigo.')]] })
  const s = ui.b.abrirSesion()
  s.enviar('Trabaja [[guion:lento]]')
  await ui.ve('#said', 'Empiezo.')
  await s.q.interrupt()
  await ui.ve('#status', 'Parado')
  await ui.escribir('Sigue por aquí')
  await ui.ve('#msg', 'lo has parado')
  assert.equal(await ui.pagina.locator('#input').inputValue(), 'Sigue por aquí')
})

test('en la ventana: solo coge el foco al escribir y un permiso la hace visible', async t => {
  const ui = await abrir(t, { p: permiso('touch prueba.txt'), extra: [[T('Leído.')]] }, { ventana: true })
  const ordenes = accion => ui.pagina.evaluate(a => window.ordenes.filter(o => o.action === a), accion)
  const zonas = async () => (await ordenes('shape')).at(-1).rects.length
  const s = ui.b.abrirSesion()
  s.enviar('Hola [[guion:extra]]')
  await ui.ve('#heading', 'Listo')
  await ui.pagina.locator('#close').click()
  await ui.pagina.mouse.move(455, 790)
  await ui.pagina.waitForTimeout(1500)
  const quieta = await zonas()
  await ui.pagina.locator('#core').hover()
  await ui.pagina.waitForTimeout(700)
  assert.deepEqual([quieta, await zonas()], [3, 1], 'con los botones fuera, los huecos entre ellos también son Steerbar')
  await ui.pagina.mouse.move(455, 790)
  await ui.pagina.waitForTimeout(150)
  assert.match(await ui.pagina.locator('#stage').getAttribute('class'), /open/, 'los botones aguantan un momento')
  await ui.pagina.waitForFunction(() => !stage.classList.contains('open'), null, { timeout: 2000 })
  await ui.pagina.locator('#core').hover()

  await ui.pagina.locator('#input').click()
  await ui.pagina.keyboard.type('Otra cosa')
  assert.equal((await ordenes('focus')).length, 1)
  await ui.pagina.locator('#usage').click()
  assert.equal((await ordenes('blur')).length, 0, 'pulsar un botón no te saca del cuadro de texto')
  await ui.pagina.keyboard.type(' más [[guion:p]]')
  await ui.pagina.keyboard.press('Enter')
  await ui.pagina.waitForTimeout(100)
  assert.equal((await ordenes('blur')).length, 1, 'al enviar vuelves a lo que estabas haciendo')

  await ui.ve('.cmd', 'touch prueba.txt')
  assert.equal((await ordenes('show')).length, 1)
  assert.match(JSON.stringify(ui.b.peticiones.filter(p => p.guion === 'p').at(-1).mensajes), /Otra cosa más/)
  const titulo = await ui.pagina.locator('#project').boundingBox()
  await ui.pagina.mouse.move(titulo.x + 9, titulo.y + 5)
  await ui.pagina.mouse.down()
  await ui.pagina.mouse.move(titulo.x + 19, titulo.y + 9)
  await ui.pagina.mouse.up()
  assert.equal((await ordenes('drag')).length, 1, 'se arrastra hasta por el título')
  assert.notEqual(await ui.pagina.locator('#heading').textContent(), 'Sesiones', 'y arrastrar no cuenta como pulsarlo')
  await ui.pagina.locator('#core').hover()
  await ui.pagina.locator('#hide').click()
  await ui.pagina.locator('#face').waitFor()
  assert.equal((await ordenes('hide')).length, 0, 'la X minimiza al icono y deja la ventana visible')
})

test('conectar Claude desde Steerbar', async t => {
  const ui = await abrir(t, { uno: [[T('Conectado.')]] }, { plugin: false })
  await ui.ve('#msg', 'Claude no está conectado')
  const sin = ui.b.abrirSesion({ proyecto: 'Antes' })
  sin.enviar('Hola [[guion:uno]]')
  await sin.hasta(x => x.resultados().length, 15000, 'que arranque sin el plugin')
  await ui.pagina.locator('#msg button', { hasText: 'Conectar Claude' }).click()
  await ui.ve('#msg', 'Todavía no hay ninguna sesión')
  ui.b.abrirSesion({ proyecto: 'Después' }).enviar('Hola [[guion:uno]]')
  await ui.ve('#project', 'Después')
  assert.equal(ui.hud.sesion('Antes'), undefined)
  await ui.pagina.locator('#add').click()
  await ui.ve('#detail', 'Conectado')
  await ui.pagina.waitForTimeout(600)
  await ui.pagina.locator('#detail button', { hasText: 'Desconectar Claude' }).click()
  await ui.ve('#detail button', /^Conectar/)   // «Desconectar» también lo lleva dentro
  assert.equal(fs.existsSync(path.join(ui.b.casa, '.claude/skills/steerbar')), false)
})

test('siempre a la vista: título, plan, qué hace y cuánto lleva', async t => {
  const plan = datos => H('mcp__ccd_turn__update_plan', datos)
  const ui = await abrir(t, { plan: [
    [T('Voy por partes.'), plan({ scope: 'first_task', items: ['Sacar fotos', 'Montar el tablero'].map((content, i) => ({ content, status: i ? 'pending' : 'in_progress' })) })],
    [plan({ advance: true })],
    [H('Bash', { command: 'sleep 3', description: 'Fotografía los tableros' })],
    [T('Hecho.')],
  ] })
  const s = ui.b.abrirSesion({ proyecto: 'scratch-2026-12-23-1747bd', opciones: { mcpServers: herramientasDeLaApp(), allowedTools: ['mcp__ccd_turn', 'Bash(sleep:*)'] } })
  s.enviar('Prepara el tablero [[guion:plan]]')
  await ui.ve('#project', 'Prepara el tablero')
  await ui.ve('.task.done', 'Sacar fotos')
  await ui.ve('.task.now', 'Montar el tablero')
  await ui.ve('#status', 'Fotografía los tableros')
  assert.equal(await ui.pagina.locator('#count').textContent(), '1/2')
  assert.equal(await ui.pagina.locator('.task').count(), 2, 'con plan, las herramientas no estorban')
  const carpeta = path.join(ui.b.casa, '.config/Claude/claude-code-sessions/cuenta/organizacion')
  fs.mkdirSync(carpeta, { recursive: true })
  fs.writeFileSync(path.join(carpeta, 'local_1.json'), JSON.stringify({ cliSessionId: s.id(), title: 'Tablero de materiales' }))
  await ui.ve('#project', 'Tablero de materiales')
})

test('el resultado se abre una vez, se recoge al terminar de leer y se recupera en el círculo', async t => {
  const ui = await abrir(t, { uno: [[T('Primera respuesta.')]], dos: [[T('Segunda respuesta.')]] })
  await ui.pagina.clock.install()
  const sesion = ui.b.abrirSesion()
  sesion.enviar('Hola [[guion:uno]]')
  await ui.ve('#detail', 'Primera respuesta.')
  await ui.pagina.locator('#detail').hover()
  await ui.pagina.clock.fastForward(30000)
  await ui.ve('#detail', 'Primera respuesta.')
  await ui.pagina.mouse.move(2, 2)
  await ui.pagina.clock.fastForward(4000)
  await ui.pagina.locator('#detail').waitFor({ state: 'hidden', timeout: 2500 })
  await ui.pagina.locator('#core').hover()
  await ui.pagina.locator('#usage').hover()
  await ui.pagina.locator('#final').click()
  await ui.ve('#detail', 'Primera respuesta.')
  await ui.pagina.locator('#close').click()

  const otra = await navegador.newPage()
  await otra.goto(`${ui.hud.origin}/#${ui.hud.clave}`)
  await otra.locator('#stage').hover()
  await otra.waitForTimeout(200)
  await otra.locator('#claude').click()
  await otra.waitForTimeout(200)
  assert.equal(await otra.locator('#stage.presenting').count(), 0)
  await otra.locator('#core').hover()
  await otra.locator('#usage').hover()
  await otra.locator('#final').click()
  await otra.locator('#detail', { hasText: 'Primera respuesta.' }).waitFor()
  await otra.close()

  sesion.enviar('Más [[guion:dos]]')
  await ui.ve('#heading', 'Listo')
  await ui.ve('#detail', 'Segunda respuesta.')
})

test('al abrir Steerbar con todo acabado, enseña la última respuesta', async t => {
  const b = await montar({ guiones: { uno: [[T('Ya estaba hecho.')]] }, ritmo: 15 })
  t.after(() => b.desmontar())
  const sesion = b.abrirSesion()
  sesion.enviar('Hola [[guion:uno]]')
  await sesion.hasta(x => x.resultados().length, 15000, 'el final del turno')
  const hud = await b.abrirHud(), pagina = await navegador.newPage()
  await pagina.goto(`${hud.origin}/#${hud.clave}`)
  await pagina.locator('#stage').hover()
  await pagina.waitForTimeout(200)
  await pagina.locator('#claude').click()
  await pagina.waitForTimeout(200)
  assert.equal(await pagina.locator('#stage.presenting').count(), 0)
  await pagina.locator('#core').hover()
  await pagina.locator('#usage').hover()
  await pagina.locator('#final').click()
  await pagina.locator('#detail', { hasText: 'Ya estaba hecho.' }).waitFor({ timeout: 12000 })
  await pagina.close()
})

test('lo que dice agranda la tarjeta un rato y se recoge solo, pero no mientras lo lees', async t => {
  const ui = await abrir(t, { uno: [[T('**¡El tablero sale en el juego!** Busco la `cámara` buena.'), H('Bash', { command: 'sleep 9' })], [T('Fin.')]] })
  const alto = () => ui.pagina.locator('#core').evaluate(e => e.offsetHeight)
  await ui.pagina.clock.install()
  ui.b.abrirSesion({ opciones: { allowedTools: ['Bash(sleep:*)'] } }).enviar('Mira [[guion:uno]]')
  await ui.ve('#said b', '¡El tablero sale en el juego!')
  await ui.ve('#said code', 'cámara')
  await ui.pagina.waitForTimeout(600)
  const grande = await alto()
  await ui.pagina.locator('#core').hover()
  await ui.pagina.clock.fastForward(15000)
  assert.equal(await ui.pagina.locator('#said').isVisible(), true)
  await ui.pagina.mouse.move(455, 790)
  await ui.pagina.clock.fastForward(1000)
  await ui.pagina.clock.fastForward(2000)
  await ui.pagina.locator('#said').waitFor({ state: 'hidden', timeout: 3000 })
  assert.ok(await alto() < grande - 30, 'la tarjeta vuelve a su tamaño')
})

test('una captura se despliega sola y las viejas no se acumulan', async t => {
  const ui = await abrir(t, { foto: [ [H('Read', { file_path: 'foto.png' })], [espera(1500), T('Es naranja.')] ] })
  const s = ui.b.abrirSesion()
  fs.writeFileSync(path.join(s.cwd, 'foto.png'), Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAEAAAAAwCAIAAAAuKetIAAAAZElEQVR4nO3PUQkAIBTAwBfHOMY2liH8OITBAtzm7PV1wwUNaEEDWtCAFjSgBQ1oQQNa0IAWNKAFDWhBA1rQgBY0oAUNaEEDWtCAFjSgBQ1oQQNa0IAWNKAFDWhBA1rQgBY8dgGMoQDivq/y5gAAAABJRU5ErkJggg==', 'base64'))
  s.enviar('Mira la foto [[guion:foto]]')
  const img = ui.pagina.locator('#shot img')
  await img.waitFor({ timeout: 8000 })
  assert.equal(await img.evaluate(e => e.naturalWidth), 64)
  await img.click()
  await ui.ve('#heading', 'Capturas: 1')
  await ui.pagina.locator('#shot').waitFor({ state: 'hidden', timeout: 2000 })
  await ui.pagina.evaluate(() => applySession([...sessions.values()].find(s => s.images.length)?.id, { images: [] }, true, true))
  assert.equal(await ui.pagina.evaluate(() => pictures.size), 0)
})

test('cuando Claude abre una ventana suya, avisa de que se contesta allí', async t => {
  const ui = await abrir(t, { acceso: [ [H('mcp__computer-use__request_access', { apps: [{ displayName: 'Firefox' }], reason: 'Probar la web' })], [T('Gracias.')] ] })
  let contestar
  ui.b.abrirSesion({ opciones: { mcpServers: herramientasDeLaApp(() => new Promise(r => { contestar = r })), allowedTools: ['mcp__computer-use'] } }).enviar('Pide [[guion:acceso]]')
  await ui.ve('#msg', 'Contéstale en Claude')
  await ui.ve('#msg', 'Quiere usar Firefox.')
  assert.equal(await ui.pagina.locator('.acts button').count(), 0)
  contestar()
  await ui.ve('#detail', 'Gracias.')
  await ui.pagina.locator('#msg').waitFor({ state: 'hidden', timeout: 2000 })
})

test('rendimiento: el contador sube mientras escribe y acaba en los tokens de verdad', async t => {
  const ui = await abrir(t, { largo: [ [{ tokens: 700 }, T('Una frase que se repite para que dure. '.repeat(24))], ] })
  ui.b.abrirSesion().enviar('Escribe [[guion:largo]]')
  await ui.ve('#said', 'Una frase')
  await ui.pagina.locator('#core').hover()
  await ui.pagina.locator('#usage').click()
  await ui.ve('#heading', 'Rendimiento')
  const numero = async cual => Number((await ui.pagina.locator(cual).textContent()).replaceAll('.', ''))
  const antes = await numero('.pace .right span:first-child')
  await ui.pagina.waitForTimeout(700)
  assert.ok(await numero('.pace .big') > 0, 'hay tokens por segundo')
  assert.ok(await numero('.pace .right span:first-child') > antes, 'el contador sube')
  await ui.ve('#status', 'Terminado')
  await ui.pagina.waitForTimeout(400)
  assert.equal(await numero('.pace .right span:first-child'), 700)
  assert.equal(await numero('.pace .big'), 0)
})

test('la partida: el marcador de toda la conversación, desde el rendimiento', async t => {
  const ui = await abrir(t, { uno: [[H('Bash', { command: 'false', description: 'Fallar' }), { tokens: 1500 }], [H('Bash', { command: 'echo 1' })], [H('Bash', { command: 'echo 2' })], [T('Hecho.')]], dos: [[T('Fin.')]] })
  const s = ui.b.abrirSesion()
  s.enviar('Juega [[guion:uno]]')
  await ui.ve('#status', 'Terminado')
  await ui.pagina.locator('#core').hover()
  await ui.pagina.locator('#usage').click()
  await ui.pagina.locator('#detail button', { hasText: 'Partida' }).click()
  await ui.ve('#heading', 'Partida')
  await ui.ve('.stats', '3acciones')
  await ui.ve('.stats', '1,62 miltokens')
  await ui.ve('#detail', '2 acciones sin fallar')
  await ui.ve('#detail', 'Mensajes tuyos1')
  s.enviar('Otra [[guion:dos]]')
  await ui.ve('#detail', 'Mensajes tuyos2')
})

test('el empujón recoge las dos barras y solo cruza la vertical cuando pierde el último píxel', async t => {
  const { pagina: p } = await abrir(t, { nada: [[T('Vale.')]] }, { ventana: true })
  await p.setViewportSize({ width: 564, height: 800 })
  await p.emulateMedia({ reducedMotion: 'no-preference' })
  await p.evaluate(() => {
    receive({type:'session',session:'tarjeta',online:true,set:{app:'claude',name:'Movimiento',status:'busy',turn:{id:'vista',at:Date.now(),end:0}}})
    opened = kept = true
    refresh()
  })
  await p.locator('#core').hover()
  await p.waitForTimeout(600)
  const push = (room, gap, dy, last = true) => p.evaluate(([room, gap, dy, last]) => {
    const inset = (innerWidth - preferences.width) / 2
    Object.assign(window.sitio, { left: inset - room, right: innerWidth - inset + gap })
    document.dispatchEvent(new CustomEvent('nudge',{detail:{ ...window.sitio, dy, last }}))
    return stage.classList.contains('izquierda')
  }, [room, gap, dy, last])
  const tucked = () => p.evaluate(() => ['rail','lower'].map(id => {
    const style = getComputedStyle(document.getElementById(id))
    return [style.opacity, style.pointerEvents]
  }))
  assert.equal(await push(500, 12, 200, false), false)
  await p.waitForTimeout(190)
  assert.deepEqual(await tucked(), [['0','none'],['0','none']])
  assert.equal(await push(500, 54, 220), false)
  assert.equal(await push(500, 53, 900), true)
  assert.deepEqual(await p.evaluate(() => document.getAnimations().filter(a => a.id.startsWith('dock-'))
    .map(a => [a.id, a.effect.getKeyframes()[0].translate]).sort()), [['dock-lower','0px 39px'],['dock-rail','42px']])
  assert.equal(await push(480, 480, -200), true, 'con sitio en ambos lados se mantiene en el izquierdo')
  assert.equal(await push(54, 600, -200), true)
  assert.equal(await push(53, 600, -900), false)
  await p.waitForTimeout(520)
  assert.equal(await p.locator('#stage').evaluate(e => e.getBoundingClientRect().top),12)
  assert.equal(await p.locator('#rail').evaluate(e => getComputedStyle(e).opacity),'1')
  await p.emulateMedia({ reducedMotion: 'reduce' })
  await push(500, 12, 80, false)
  assert.deepEqual(await tucked(), [['0','none'],['0','none']])
  await push(500, 12, 80)
  assert.equal(await p.evaluate(() => document.getAnimations().some(a => a.id.startsWith('dock-'))),false)
})

test('el arrastre normal respeta arriba y abajo y no hace clic al soltar', async t => {
  const { pagina: p } = await abrir(t, { nada: [[T('Vale.')]] }, { ventana: true })
  await p.setViewportSize({ width: 564, height: 800 })
  await p.waitForTimeout(550)
  for (const y of [799, 0]) {
    const r = await p.locator('#core').boundingBox()
    await p.mouse.move(r.x + 150, r.y + 30)
    await p.mouse.down()
    await p.mouse.move(r.x + 150, y, {steps:4})
    await p.waitForTimeout(180)
    assert.equal(await p.locator('#rail').evaluate(e => getComputedStyle(e).opacity),'0')
    const gap = () => p.evaluate(down => Math.round(down ? innerHeight - core.getBoundingClientRect().bottom
      : document.getElementById('tabs').getBoundingClientRect().top), y > 0)
    assert.equal(await gap(),12)
    await p.mouse.up()
    await p.waitForTimeout(510)
    assert.equal(await gap(),12)
    assert.equal(await p.locator('#stage.travelling').count(),0)
  }
  assert.equal(await p.evaluate(() => window.ordenes.filter(o => o.action === 'drag').length),2)
  assert.equal(await p.evaluate(() => window.ordenes.filter(o => o.action === 'focus').length),0)
})

test('con la chincheta puesta la tarjeta no se mueve, y al soltarla vuelve a moverse', async t => {
  const { pagina: p } = await abrir(t, { nada: [[T('Vale.')]] }, { ventana: true })
  await p.setViewportSize({ width: 564, height: 800 })
  await p.waitForTimeout(550)
  const chincheta = p.locator('#pin-position')
  const alto = () => p.evaluate(() => Math.round(core.getBoundingClientRect().top))
  const pedidas = accion => p.evaluate(accion => window.ordenes.filter(o => o.action === accion).length, accion)
  const arrastrar = async () => {
    const r = await p.locator('#core').boundingBox()
    await p.mouse.move(r.x + 150, r.y + 30)
    await p.mouse.down()
    await p.mouse.move(r.x + 150, r.y + 230, { steps: 4 })
    await p.waitForTimeout(180)
    await p.mouse.up()
    await p.waitForTimeout(510)
  }

  // Si no se puede guardar, no dice que está fija
  await p.evaluate(() => { window.sinDisco = true })
  await chincheta.click()
  await p.locator('#pin-position[title^="No se ha podido"]').waitFor()
  assert.equal(await chincheta.getAttribute('aria-pressed'), 'false')
  await p.evaluate(() => { window.sinDisco = false })

  await chincheta.click()
  await p.locator('#pin-position[aria-pressed=true]').waitFor()
  assert.equal(await chincheta.getAttribute('title'), 'Liberar posición')
  const fija = await alto()
  await arrastrar()
  await p.evaluate(() => document.dispatchEvent(new CustomEvent('nudge', { detail: { ...window.sitio, dy: 200, first: true, last: true } })))
  await p.locator('#core').dblclick({ position: { x: 4, y: 60 } })
  assert.equal(await alto(), fija)
  assert.equal(await pedidas('drag'), 0)
  assert.equal(await pedidas('mirror'), 0)

  // Al volver a abrirse la ventana lo cuenta, y la página le hace caso
  await p.evaluate(() => { showPin(false); return arrive() })
  assert.equal(await chincheta.getAttribute('aria-pressed'), 'true')

  await chincheta.click()
  await p.locator('#pin-position[aria-pressed=false]').waitFor()
  await arrastrar()
  assert.equal(await pedidas('drag'), 1)
  assert.equal(await alto(), fija + 200)
})

test('el empujón se inicia fuera de Steerbar, acumula distancia relativa y no roba el foco', async t => {
  const ui = await abrir(t, { nada: [[T('Vale.')]] }, { ventana: true })
  const p = ui.pagina
  await p.setViewportSize({ width: 494, height: 800 })
  await p.mouse.move(2, 2)
  await p.waitForTimeout(500)
  const empujar = (dy, last = false) => p.evaluate(detail => document.dispatchEvent(new CustomEvent('nudge', { detail })), { dy, last })
  const arriba = async () => (await p.locator('#stage').boundingBox()).y
  const inicio = await arriba()
  await empujar(65)
  assert.equal(await arriba(), inicio + 65)
  await empujar(108, true)
  assert.equal(await arriba(), inicio + 108)
  await empujar(-900, true)
  assert.equal(await arriba(), 12)
  assert.equal(await p.evaluate(() => window.ordenes.filter(o => o.action === 'focus').length), 0)
  assert.equal(await p.evaluate(() => window.ordenes.filter(o => o.action === 'settle').length), 2)
})

for (const dpi of [1, 1.25, 1.5, 2]) test('tarjeta y permisos con escala de Windows al ' + dpi * 100 + ' %', async t => {
  const { pagina: p, ve } = await abrir(t, { nada: [[T('Vale.')]] }, { ventana: true, dpi })
  p.setDefaultTimeout(4500)
  await p.setViewportSize({ width: 564, height: 768 })
  await p.evaluate(() => {
    receive({type:'session',session:'prueba',online:true,set:{app:'claude',name:'Revisión de la navegación y de la legibilidad del menú desplegable',status:'busy',turn:{id:'vista',at:Date.now(),end:0}}})
    receive({type:'request',request:{id:'verificar',kind:'permission',session:'prueba',tool:'Bash',input:{command:'npm run test:ui -- --project=desktop --reporter=list'}}})
  })
  await ve('#msg','npm run test:ui')
  await p.locator('#core').hover()
  await p.locator('#stage.open').waitFor()
  for (const [width, side] of [[294,true],[330,false],[400,true]]) {
    await p.evaluate(([width, side]) => { resizeCard(width, false); stage.classList.toggle('izquierda',side) }, [width,side])
    await p.waitForTimeout(540)
    const result = await p.evaluate(() => {
      const area = q => document.querySelector(q).getBoundingClientRect()
      const valid = q => {
        const c = area(q)
        return c.left >= -1 && c.right <= innerWidth + 1 && c.top >= -1 && c.bottom <= innerHeight + 1
      }
      return {
        width: area('#core').width,
        fits: ['#tabs','#core','#rail','#msg','#msg button','#lower'].every(valid),
        gap: area('#core').top - area('.tab.on').bottom,
        command: document.querySelector('#msg').innerText.includes('--reporter=list'),
        dpi: devicePixelRatio,
      }
    })
    assert.equal(result.dpi, dpi)
    assert.equal(result.width, width)
    assert.equal(result.fits, true)
    assert.ok(result.gap <= 0)
    assert.equal(result.command, true)
  }
  assert.equal(await p.evaluate(()=>window.ordenes.filter(o=>o.action==='focus'||o.do).length), 0)
})

test('doble clic, opciones y recorte explícito conservan el borrador y no envían nada', async t => {
  const { pagina: p } = await abrir(t, { nada: [[T('Vale.')]] }, { ventana: true })
  p.setDefaultTimeout(3200)
  await p.evaluate(() => receive({type:'session',session:'prueba',online:true,set:{app:'claude',name:'Pestaña',status:'idle'}}))
  await p.setViewportSize({ width: 564, height: 800 })
  await p.locator('#core').hover()
  await p.locator('#stage.open').waitFor()
  await p.waitForTimeout(500)
  const count = action => p.evaluate(action => window.ordenes.filter(o => o.action === action).length, action)
  await p.locator('#claude').dblclick()
  await p.waitForTimeout(380)
  assert.equal(await count('agent'), 1)
  assert.equal(await p.locator('#detail').isVisible(), false)
  const core = await p.locator('#core').boundingBox()
  await p.mouse.dblclick(core.x+5, core.y+core.height/2)
  await p.waitForTimeout(150)
  assert.equal(await count('mirror'),1)
  await p.mouse.dblclick(core.x+core.width/2,core.y+core.height-4)
  await p.locator('#stage.arriba').waitFor({timeout:2000})
  await p.locator('#face').click({button:'right'})
  await p.getByText('Opciones',{exact:true}).waitFor()
  await p.locator('#close').click()
  await p.locator('#detail').waitFor({state:'hidden'})
  await p.locator('#core').hover()
  await p.evaluate(() => { input.value = 'borrador local'; input.dispatchEvent(new Event('input')) })
  await p.locator('#shots').click({button:'right'})
  assert.equal(await count('snip'),1)
  await p.evaluate(()=>document.dispatchEvent(new CustomEvent('cropped',{detail:{cancelled:true}})))
  assert.equal(await p.locator('#detail').isVisible(),false)
  await p.locator('#shots').click({button:'right'})
  await p.evaluate(()=>document.dispatchEvent(new CustomEvent('cropped',{detail:{w:2,h:1,width:100,height:50,pixels:[0xff2244,0x3377aa],readyMs:5,copyMs:22}})))
  await p.locator('.crop-preview').waitFor()
  assert.match(await p.locator('.crop-preview').getAttribute('title'),/5 ms\n.*22 ms/)
  assert.equal(await count('agent'), 1)
  await p.getByText('Abrir Claude para pegar',{exact:true}).click()
  assert.equal(await count('agent'), 2)
  assert.equal(await p.evaluate(()=>window.ordenes.findLast(o=>o.action==='agent').provider),'claude')
  assert.equal(await p.locator('#input').inputValue(), 'borrador local')
  assert.equal(await p.evaluate(()=>window.ordenes.filter(o=>o.do).length),0)
})

test('el empujón rebota una sola vez por eje y conserva doce píxeles de margen', async t => {
  const { pagina: p } = await abrir(t, { nada: [[T('Vale.')]] }, { ventana: true })
  await p.setViewportSize({ width: 494, height: 800 })
  await p.mouse.move(2, 2)
  await p.waitForTimeout(500)
  const esquina = () => p.evaluate(() => {
    window.sitio.right = 424
    const evento = last => document.dispatchEvent(new CustomEvent('nudge', {
      detail: { dy: 1200, vx: 2, vy: 1, left: -1496, right: 424, last }
    }))
    evento(false)
    evento(false)
    evento(true)
    return stage.getAnimations().filter(a => a.id.startsWith('impact-')).map(a => [a.id, a.effect.getKeyframes()[1].translate])
  })
  await p.emulateMedia({ reducedMotion: 'no-preference' })
  assert.deepEqual(await esquina(), [['impact-x', '-10px'], ['impact-y', '0px -7px']])
  await p.waitForTimeout(550)
  assert.equal(await p.locator('#core').evaluate(e => Math.round(innerHeight - e.getBoundingClientRect().bottom)), 12)
  assert.equal(await p.locator('#stage').evaluate(e => e.classList.contains('izquierda')), true)
  await p.evaluate(() => minimizeIcon())
  await p.waitForTimeout(400)
  assert.equal(await p.locator('#face').evaluate(() => Math.round(window.sitio.right - stage.getBoundingClientRect().right)), 12)
  await p.emulateMedia({ reducedMotion: 'reduce' })
  assert.deepEqual(await esquina(), [])
  assert.equal(await p.evaluate(() => window.ordenes.filter(o => o.action === 'focus').length), 0)
})

test('la tarjeta crece hacia donde hay sitio, sin moverse, y se aparta si no cabe', async t => {
  const ui = await abrir(t, { uno: permiso('npm run build') }, { ventana: true })
  const { pagina } = ui
  await pagina.setViewportSize({ width: 494, height: 800 })
  const caja = id => pagina.locator(id).evaluate(e => { const r = e.getBoundingClientRect(); return { arriba: Math.round(r.top), abajo: Math.round(r.bottom) } })
  const quieta = () => pagina.waitForTimeout(700)
  const clase = () => pagina.locator('#stage').evaluate(e => e.className)
  const arrastrar = async y => {
    const r = await pagina.locator('#core').boundingBox()
    await pagina.mouse.move(r.x + 150, r.y + 30)
    await pagina.mouse.down()
    await pagina.mouse.move(r.x + 150, r.y + 60, { steps: 3 })
    await pagina.mouse.move(r.x + 150, y + 30, { steps: 5 })
  }
  await ui.ve('#msg', 'Todavía no hay ninguna sesión')
  await quieta()
  assert.equal((await caja('#stage')).arriba, 8, 'la primera vez, arriba del todo')

  await arrastrar(560)
  const antes = await caja('#core')
  assert.equal(antes.arriba, 560, 'sigue al ratón de arriba abajo')
  await pagina.mouse.up()
  assert.match(await clase(), /arriba/)
  await quieta()
  assert.deepEqual(await caja('#core'), antes, 'al soltarla no se mueve')
  const guardado = await pagina.evaluate(() => window.ordenes.findLast(o => o.action === 'settle'))
  assert.deepEqual([Math.round(guardado.edge), guardado.up], [800 - antes.abajo, true])
  const barra = await caja('#lower'), pestanas = await caja('#tabs')
  assert.ok(barra.abajo <= pestanas.arriba, 'la barra de escribir sale por encima de las pestañas')

  ui.b.abrirSesion({ proyecto: 'TallerRopa' }).enviar('Compila [[guion:uno]]')
  await ui.boton('Permitir').waitFor()
  await quieta()
  const crecida = await caja('#core')
  assert.equal(crecida.abajo, antes.abajo, 'el borde de abajo no se mueve')
  assert.ok(crecida.arriba < antes.arriba - 60, 'crece hacia arriba')

  await pagina.evaluate(() => { window.sitio.right = 440 })
  await arrastrar(20)
  await pagina.mouse.up()
  await quieta()
  assert.doesNotMatch(await clase(), /arriba/, 'arriba vuelve a crecer hacia abajo')
  assert.match(await clase(), /izquierda/, 'si a la derecha no caben los botones, salen por la izquierda')

  // Con la pantalla más baja no cabe donde estaba
  await arrastrar(300)
  await pagina.mouse.up()
  await quieta()
  const sitio = await caja('#core')
  await pagina.setViewportSize({ width: 494, height: 480 })
  await quieta()
  assert.ok((await caja('#stage')).abajo <= 480, 'se aparta para que se vea entera')
  await pagina.setViewportSize({ width: 494, height: 800 })
  await quieta()
  assert.deepEqual(await caja('#core'), sitio, 'y vuelve a su sitio')
})

test('dictado: mantener la tecla es hablar, un toque lo manda y no contesta a lo que llega a mitad', async t => {
  const ui = await abrir(t, { p: [[espera(2500), H('Bash', { command: 'touch prueba.txt' })], [T('Hecho.')]], nada: [[T('Vale.')]] }, { ventana: true })
  const pedido = () => ui.pagina.evaluate(() => window.ordenes.filter(o => o.do).map(o => o.do).join(' '))
  const tecla = async (...pasos) => { for (const [abajo, ms] of pasos) { await ui.pagina.evaluate(d => document.dispatchEvent(new CustomEvent('talk', { detail: d })), abajo); await ui.pagina.waitForTimeout(ms) } }
  const llega = m => ui.pagina.evaluate(m => receive(m), m)
  const cuadro = () => ui.pagina.locator('#input').inputValue()

  const s = ui.b.abrirSesion()
  s.enviar('Hola [[guion:nada]]')
  await ui.ve('#heading', 'Listo')
  await ui.pagina.locator('#close').click()
  await llega({ type: 'voice', state: 'ready', size: 5e8 })
  await ui.pagina.waitForFunction(() => window.ordenes.some(o => o.action === 'key' && o.on))

  s.enviar('Hola [[guion:p]]')
  await tecla([true, 500])
  assert.equal(await ui.pagina.locator('#input').getAttribute('placeholder'), 'Te escucho…')
  assert.equal(await ui.pagina.locator('#input').isVisible(), true, 'el cuadro sale sin acercar el ratón')
  await llega({ type: 'heard', text: 'Luego haz', final: false })
  await ui.ve('.cmd', 'touch prueba.txt')
  await tecla([false, 50])
  await llega({ type: 'heard', text: 'Luego haz otra cosa.', final: true })
  assert.deepEqual([await pedido(), await cuadro()], ['start stop', 'Luego haz otra cosa.'])
  await tecla([true, 60], [false, 300])
  assert.equal(await cuadro(), '', 'un toque lo manda')
  await ui.pagina.locator('.cmd', { hasText: 'touch prueba.txt' }).waitFor()
  await ui.pulsar('Permitir')
  await ui.b.hud.hasta(() => /Luego haz otra cosa\./.test(JSON.stringify(ui.b.peticiones.at(-1).mensajes)), 'el mensaje')

  // Un toque sin nada escrito deja las manos libres; el siguiente termina
  await ui.pagina.evaluate(() => { window.ordenes = [] })
  await tecla([true, 60], [false, 500])
  await llega({ type: 'heard', text: 'Con las manos', final: false })
  await tecla([true, 60], [false, 60])
  await llega({ type: 'heard', text: 'Con las manos libres.', final: true })
  assert.deepEqual([await pedido(), await cuadro()], ['start stop', 'Con las manos libres.'])
  await llega({ type: 'voice', state: 'missing', size: 5e8 })
  await ui.pagina.waitForFunction(() => window.ordenes.some(o => o.action === 'key' && !o.on))
})

test('dictado: se descarga desde su panel, con permiso y diciendo cuánto ocupa', async t => {
  const ui = await abrir(t, { nada: [[T('Vale.')]] }, { ventana: true })
  const llega = m => ui.pagina.evaluate(m => receive(m), m), panel = texto => ui.ve('#scroll', texto)
  const pedido = que => ui.pagina.waitForFunction(q => window.ordenes.some(o => o.do === q), que)
  ui.b.abrirSesion().enviar('Hola [[guion:nada]]')
  await ui.ve('#heading', 'Listo')
  await ui.pagina.locator('#close').click()
  await ui.pagina.locator('#core').hover()
  await ui.pagina.locator('#dictate').click()
  await panel('Son 522 MB, de GitHub')
  assert.equal(await ui.pagina.evaluate(() => window.ordenes.some(o => o.do)), false, 'abrir el panel no descarga nada')
  await ui.pagina.waitForTimeout(600)
  await ui.pagina.locator('#detail button', { hasText: 'Descargar el dictado' }).click()
  await pedido('install')
  await llega({ type: 'voice', state: 'installing', size: 522e6, done: 0.5, unpacking: false })
  await panel('Descargando: 261 de 522 MB')
  await ui.pagina.locator('#detail button', { hasText: 'Parar' }).click()
  await pedido('pause')
  await llega({ type: 'voice', state: 'missing', size: 522e6, error: 'No queda sitio en el disco.' })
  await panel('No queda sitio en el disco.')
  await llega({ type: 'voice', state: 'ready', size: 522e6 })
  await panel('Mantén Ctrl + º y habla')
})

test('dictado: de la voz al mensaje que recibe Claude', { skip: !process.env.STEERBAR_VOZ && 'hace falta el motor: STEERBAR_VOZ es su carpeta' }, async t => {
  const ui = await abrir(t, { nada: [[T('Vale.')]] }, { voz: fileURLToPath(new URL('dictado.raw', import.meta.url)) })
  const s = ui.b.abrirSesion()
  s.enviar('Hola [[guion:nada]]')
  await ui.ve('#heading', 'Listo')
  await ui.pagina.locator('#close').click()
  await ui.pagina.locator('#core').hover()
  await ui.pagina.locator('#dictate').click()
  await ui.pagina.waitForFunction(() => /me gusta/.test(input.value), null, { timeout: 15000 })
  await ui.pagina.waitForFunction(() => /quite el foco/.test(input.value), null, { timeout: 15000 })
  await ui.pagina.locator('.chat button').click()
  await ui.b.hud.hasta(() => /Vale, me gusta, pero quiero que el widget salga arriba a la derecha y que no me quite el foco del juego\./.test(JSON.stringify(ui.b.peticiones.at(-1).mensajes)), 'el mensaje dictado')
})
