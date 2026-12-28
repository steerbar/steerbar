// Las fotos de la tarjeta que salen en la web, y la que se ve al compartir un enlace. Salen de la página
// de muestra, con datos de mentira. Hay que repetirlas si cambia cómo se ve la tarjeta:
//
//   node web/fotos.mjs
import { createRequire } from 'node:module'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const AQUI = path.dirname(fileURLToPath(import.meta.url)), RAIZ = path.resolve(AQUI, '..'), SALIDA = path.join(AQUI, 'imagenes')
const { chromium } = createRequire(path.join(RAIZ, 'pruebas/package.json'))('playwright')
const ANCHO = 494, ALTO = 900

// Nombre de la foto: la fila de la muestra, su botón y lo que tarda en verse
const FOTOS = {
  bienvenida: ['Al abrir', 'Primeros pasos'], trabaja: ['Qué hace ahora', 'Una acción'], pestanas: ['Pestañas', 'Tres'], permiso: ['Permiso', 'Comando corto'], pregunta: ['Pregunta', 'Una'],
  dictar: ['Dictado', 'Hablar', 5200], opciones: ['Preferencias', 'Opciones'], chatgpt: ['Ocultar y barra', 'ChatGPT'], plugins: ['Panel', 'Los que hay'], encender: ['Panel', 'Antes de encenderlo'],
  hermes: ['Agentes que añaden', 'Hermes trabaja'], clara: ['Apariencia', 'Clara', 2600], papel: ['Apariencia', 'Papel claro · Claude'], estilos: ['Apariencia', 'Cada uno con su estilo · ChatGPT'],
}

const browser = await chromium.launch(), medidas = {}, fallos = []
fs.mkdirSync(SALIDA, { recursive: true })
async function abrir() {
  const p = await (await browser.newContext({ viewport: { width: 1200, height: ALTO }, deviceScaleFactor: 2, reducedMotion: 'reduce', locale: 'es-ES', timezoneId: 'Europe/Madrid' })).newPage()
  p.on('pageerror', e => fallos.push(String(e)))
  await p.addInitScript(() => { let s = 7; Math.random = () => (s = (s * 16807) % 2147483647) / 2147483647 })
  await p.clock.install({ time: new Date('2026-12-28T12:00:00') })
  await p.goto(pathToFileURL(path.join(RAIZ, 'interfaz/index.html')).href)
  await p.clock.pauseAt(new Date('2026-12-28T12:00:10'))
  await p.addStyleTag({ content: 'html,body{background:transparent!important}#window{background:none!important}#demo{visibility:hidden}' })
  return p
}
async function una([nombre, [fila, boton, espera = 1750]]) {
  const p = await abrir()
  await p.clock.runFor(200)
  const esta = await p.evaluate(([fila, boton]) => { const b = [...document.querySelectorAll('#demo li')].find(li => li.querySelector('b').lastChild.textContent === fila)?.querySelectorAll('button'); const uno = [...b ?? []].find(x => x.textContent === boton); uno?.click(); return !!uno }, [fila, boton])
  if (!esta) return fallos.push(`la muestra ya no tiene «${fila} › ${boton}»`)
  await p.clock.runFor(espera)
  await p.evaluate(() => { kept = true; refresh() })
  await p.clock.runFor(1500)
  // Lo que se está moviendo, en su final. No vale `animations: 'disabled'`: también da por terminado lo que
  // espera parado, como el relleno de «Siempre», y la foto saldría con la regla ya guardada
  for (let i = 0; i < 12; i++) {
    if (!await p.evaluate(() => { const all = document.getAnimations().filter(a => a.playState === 'running' && !(a.timeline instanceof ScrollTimeline)); for (const a of all) { try { a.finish() } catch { a.cancel() } } return all.length })) break
    await p.clock.runFor(60)
  }
  // Lo justo alrededor de lo que se ve, con sitio para la sombra
  const caja = await p.evaluate(() => {
    const c = [...document.querySelectorAll('.stage>:not(.air),.rail')].filter(e => e.checkVisibility({ opacityProperty: true })).map(e => e.getBoundingClientRect()).filter(r => r.height)
    return [Math.min(...c.map(r => r.left)), Math.min(...c.map(r => r.top)), Math.max(...c.map(r => r.right)), Math.max(...c.map(r => r.bottom))]
  })
  const x = Math.max(0, Math.floor(caja[0]) - 30), y = Math.max(0, Math.floor(caja[1]) - 18), width = Math.min(ANCHO, Math.ceil(caja[2]) + 30) - x, height = Math.min(ALTO, Math.ceil(caja[3]) + 36) - y
  const png = await p.screenshot({ clip: { x, y, width, height }, omitBackground: true })
  const webp = await p.evaluate(async b64 => {
    const img = new Image()
    img.src = 'data:image/png;base64,' + b64
    await img.decode()
    const c = Object.assign(document.createElement('canvas'), { width: img.width, height: img.height })
    c.getContext('2d').drawImage(img, 0, 0)
    return c.toDataURL('image/webp', .92).split(',')[1]
  }, png.toString('base64'))
  fs.writeFileSync(path.join(SALIDA, nombre + '.webp'), Buffer.from(webp, 'base64'))
  medidas[nombre] = [width, height]
  await p.context().close()
}
await Promise.all(Object.entries(FOTOS).map(una))
fs.writeFileSync(path.join(SALIDA, 'medidas.json'), JSON.stringify(Object.fromEntries(Object.keys(FOTOS).filter(n => medidas[n]).map(n => [n, medidas[n]])), null, 1) + '\n')

/* La de compartir: 1200 × 630, con el lema y un permiso esperando */
{
  const p = await browser.newPage({ viewport: { width: 1200, height: 630 } })
  const foto = 'data:image/webp;base64,' + fs.readFileSync(path.join(SALIDA, 'permiso.webp')).toString('base64'), cara = fs.readFileSync(path.join(AQUI, 'favicon.svg'), 'utf8')
  await p.setContent(`<style>*{margin:0;box-sizing:border-box}body{width:1200px;height:630px;background:#111;color:#f1f0ed;font-family:'Segoe UI Variable Display','Segoe UI',system-ui,sans-serif;position:relative;overflow:hidden}
    .letra{position:absolute;left:72px;top:72px;height:486px;display:flex;flex-direction:column}
    .marca{display:flex;align-items:center;gap:16px;font-size:36px;font-weight:650;letter-spacing:-.045em}.marca svg{width:52px;height:52px}.marca svg>rect{fill:#f1f0ed}.marca svg g{fill:#111}
    h1{margin-top:62px;font-size:88px;line-height:1;letter-spacing:-.05em}h1 span{color:#8f8d88}.pie{margin-top:auto;font-size:25px;color:#b9b7b2}
    .mundo{position:absolute;right:0;top:0;width:478px;height:630px}.mundo img{position:absolute;left:6px;top:132px;width:${medidas.permiso[0] * 1.06}px}</style>
    <div class="letra"><div class="marca">${cara}steerbar</div><h1>Menos ruido.<br><span>Más control.</span></h1><p class="pie">Claude y ChatGPT, a la vista en Windows 11</p></div>
    <div class="mundo"><svg width="478" height="630" viewBox="0 0 40 52.7" preserveAspectRatio="xMidYMid slice"><path fill="#ffb27d" d="M0 0H60V80H0z"/><circle cx="31" cy="7" r="3.4" fill="#fff0d0"/><path fill="#8a4b6b" d="M-20 40Q6 26 22 37T60 31V80H-20z"/><path fill="#5e2f52" d="M-20 45Q12 37 60 44V80H-20z"/></svg><img src="${foto}"></div>`)
  await p.locator('.mundo img').evaluate(i => i.decode())
  await p.screenshot({ path: path.join(SALIDA, 'social.png') })
}
await browser.close()
for (const f of fallos) console.error(f)
console.log(`${Object.keys(medidas).length} fotos y la de compartir en ${path.relative(process.cwd(), SALIDA)}`)
if (fallos.length) process.exit(1)
