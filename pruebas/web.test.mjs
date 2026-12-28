// La web: que se monte con las guías de ahora, que no lleve a sitios que no existen y que lo que enseña
// funcione de verdad. Cada prueba la monta en su carpeta, y la abre como con doble clic.
import { test, before, after } from 'node:test'
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { montar } from './banco.mjs'

const { chromium } = await import(process.env.STEERBAR_PLAYWRIGHT ?? 'playwright')
let navegador
before(async () => { navegador = await chromium.launch({ executablePath: process.env.STEERBAR_CHROMIUM }) })
after(() => navegador?.close())

const RAIZ = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const ORDENADOR = { viewport: { width: 1440, height: 900 } }, MOVIL = { viewport: { width: 375, height: 812 }, hasTouch: true, isMobile: true }

async function montada(t, pantalla = ORDENADOR) {
  const sitio = fs.mkdtempSync(path.join(os.tmpdir(), 'steerbar-web-')), fallos = []
  const r = spawnSync(process.execPath, [path.join(RAIZ, 'web/montar.mjs'), '--en=' + sitio], { encoding: 'utf8' })
  assert.equal(r.status, 0, r.stderr)
  const contexto = await navegador.newContext(pantalla), pagina = await contexto.newPage()
  pagina.setDefaultTimeout(10000)
  pagina.on('pageerror', e => fallos.push(e.message))
  pagina.on('console', m => { if (m.type() === 'error') fallos.push(m.text()) })
  t.after(async () => {
    await contexto.close()
    fs.rmSync(sitio, { recursive: true, force: true })
    assert.deepEqual(fallos, [], 'la página no da errores')
  })
  return { sitio, pagina, abre: archivo => pagina.goto(pathToFileURL(path.join(sitio, archivo)).href) }
}

test('todas las páginas de la web se abren sin errores, caben en un móvil y sus enlaces llevan a algo', async t => {
  const { sitio, pagina, abre } = await montada(t, MOVIL)
  const paginas = fs.readdirSync(sitio).filter(f => f.endsWith('.html') && f !== '404.html'), titulos = new Set(), anclas = {}, enlaces = []
  assert.ok(paginas.length > 15, 'están todas')
  for (const una of paginas) {
    await abre(una)
    const v = await pagina.evaluate(() => ({
      titulo: document.title, h1: document.querySelectorAll('h1').length, ancho: document.documentElement.scrollWidth, sinTexto: [...document.images].filter(i => !i.alt).length,
      anclas: [...document.querySelectorAll('[id]')].map(e => e.id), enlaces: [...document.querySelectorAll('[href],[src]')].map(e => e.getAttribute('href') ?? e.getAttribute('src')),
      menu: document.querySelector('.menu [aria-current]')?.getAttribute('href'),
    }))
    assert.deepEqual([v.h1, v.ancho, v.sinTexto, v.menu], [1, 375, 0, una], una)
    titulos.add(v.titulo)
    anclas[una] = new Set(v.anclas)
    enlaces.push(...v.enlaces.map(a => [una, a]))
  }
  assert.equal(titulos.size, paginas.length, 'cada una con su título')
  // La de «no está» sale desde cualquier dirección: lo suyo se busca desde la raíz
  const noEsta = fs.readFileSync(path.join(sitio, '404.html'), 'utf8')
  assert.ok(noEsta.includes('<base href="/">'))
  for (const [, a] of noEsta.matchAll(/(?:href|src)="([^"#]+)/g)) if (a !== '/') enlaces.push(['404.html', a])
  const rotos = enlaces.filter(([una, a]) => {
    if (/^https?:/.test(a)) return false
    const [archivo, ancla] = a.split('#')
    return archivo && !fs.existsSync(path.join(sitio, archivo)) || ancla && !anclas[archivo || una]?.has(decodeURIComponent(ancla))
  })
  assert.deepEqual(rotos, [])
})

test('el buscador de la web encuentra sin tildes y con otras palabras, y lleva a su apartado', async t => {
  const { pagina, abre } = await montada(t)
  await abre('index.html')
  const primero = pagina.locator('#hallado a').first()
  for (const [que, destino] of [['pestana', 'mirar.html#las-pestanas'], ['desinstalar', 'instalar.html#quitarlo'], ['instalar', 'instalar.html'], ['agent.can', 'hacer-un-plugin.html#steerbar-json']]) {
    await pagina.keyboard.press('Control+k')
    await pagina.locator('#que').fill(que)
    await pagina.waitForFunction(destino => document.querySelector('#hallado a')?.getAttribute('href') === destino, destino)
    await pagina.keyboard.press('Escape')
  }
  await pagina.keyboard.press('/')
  await pagina.locator('#que').fill('cada agente la suya')
  assert.match(await primero.innerText(), /Cada agente, con la suya/)
  await pagina.keyboard.press('Enter')
  await pagina.waitForURL(/apariencias\.html#cada-agente-con-la-suya$/)
  await pagina.locator('.indice .aqui', { hasText: 'Cada agente, con la suya' }).waitFor()
  await pagina.keyboard.press('Control+k')
  await pagina.locator('#que').fill('xilófono')
  await pagina.locator('#hallado p', { hasText: 'Nada con «xilófono»' }).waitFor()
})

async function unEncargo(t, pantalla) {
  const { pagina, abre } = await montada(t, pantalla)
  await abre('index.html')
  await pagina.locator('#juego').scrollIntoViewIfNeeded()
  const tarjeta = pagina.frameLocator('#tarjeta'), permitir = tarjeta.locator('.acts .yes'), rotulo = texto => pagina.locator('#cuenta', { hasText: texto }).waitFor({ timeout: 20000 })
  await rotulo('Te necesita un momento')
  await permitir.waitFor()
  assert.equal(await pagina.locator('#cartel').count(), 0, 'la foto de respaldo se ha ido')
  // También porque, recién salido el aviso, un clic no cuenta
  await pagina.waitForTimeout(2500)
  assert.equal(await permitir.isVisible(), true, 'no se contesta solo')
  await (pantalla.hasTouch ? permitir.tap() : permitir.click())
  await rotulo('Ahora saltas un 20 % más')
  await pagina.locator('#record.sale').waitFor({ state: 'attached' })
  // Los demás casos cambian la tarjeta y el rótulo, y uno no se queda con la apariencia del otro
  for (const [caso, texto, dentro, vestida] of [['Otro agente', 'Hermes llega', 'Resumen de la semana', false], ['Otra apariencia', 'una apariencia clara', 'Subir el salto del jugador', true], ['Una pregunta', 'Quiere saber algo', '¿Qué salto prefieres?', false]]) {
    await pagina.locator('#casos button', { hasText: caso }).click()
    await rotulo(texto)
    await tarjeta.locator(vestida ? '#stage.skinned' : '#stage:not(.skinned)', { hasText: dentro }).waitFor()
  }
}
test('en la portada, el encargo espera a que lo permitas y acaba en un salto más alto', t => unEncargo(t, ORDENADOR))
test('en la portada, desde un móvil, el encargo se permite con el dedo', t => unEncargo(t, MOVIL))

test('si la tarjeta de la portada no carga, sale su foto', async t => {
  const { sitio, pagina, abre } = await montada(t)
  fs.writeFileSync(path.join(sitio, 'muestra/index.html'), '')
  await abre('index.html')
  await pagina.waitForFunction(() => getComputedStyle(document.getElementById('cartel')).opacity === '1')
  assert.ok(await pagina.locator('#cartel img').evaluate(i => i.naturalWidth) > 0)
})

/* Lo que copiaría quien la lee: el texto de los bloques y la pieza que se baja */
async function unPlugin(t, programa) {
  const { sitio, pagina, abre } = await montada(t)
  await abre('index.html')
  const bloque = nombre => pagina.locator('.codigo', { has: pagina.locator('.barra span', { hasText: nombre }) }).locator('code').evaluate(e => e.textContent)
  const ficha = JSON.parse(await bloque('steerbar.json')), archivo = programa.at(-1), codigo = await bloque(archivo), pieza = 'steerbar.' + archivo.split('.')[1]
  if (JSON.stringify(ficha.run) !== JSON.stringify(programa)) assert.ok(codigo.includes(JSON.stringify(programa).replaceAll(',', ', ')), 'dice qué se cambia en la ficha')
  const b = await montar({ guiones: [], plugin: false }), carpeta = path.join(b.datos, 'plugins/loro')
  t.after(() => b.desmontar())
  fs.mkdirSync(carpeta, { recursive: true })
  fs.writeFileSync(path.join(carpeta, 'steerbar.json'), JSON.stringify({ ...ficha, run: programa }))
  fs.writeFileSync(path.join(carpeta, archivo), codigo)
  fs.copyFileSync(path.join(sitio, 'kit', pieza), path.join(carpeta, pieza))
  b.encender('loro')
  const hud = await b.abrirHud()
  await hud.hasta(h => [...h.sesiones.values()].some(s => s.app === 'loro' && s.name === 'Escríbeme algo'), 'la conversación del loro')
  await pagina.goto(`${hud.origin}/#${hud.clave}`)
  await pagina.locator('#face').hover()
  await pagina.locator('#app-loro').click()
  await pagina.locator('#input').fill('hola')
  await pagina.keyboard.press('Enter')
  await pagina.locator('#detail', { hasText: 'Has dicho: hola' }).waitFor()
}
test('el plugin que enseña la web funciona tal cual', t => unPlugin(t, ['node', 'loro.mjs']))
test('el plugin que enseña la web funciona también en Python', { skip: spawnSync('py', ['-3', '--version']).status !== 0 && 'hace falta Python' }, t => unPlugin(t, ['py', '-3', 'loro.py']))
