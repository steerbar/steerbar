// Saca todos los estados de la tarjeta para retocarlos en Figma: cada uno en foto, a 3x y con el fondo
// transparente, y en SVG con los textos, las formas y las capas de verdad (vectores.js), suelto y en tableros.
//
//   node diseno/capturas.mjs [carpeta]               en ../capturas-figma si no se dice otra
//   node diseno/capturas.mjs [carpeta] --solo=texto  solo los estados que lleven ese texto
//   node diseno/capturas.mjs [carpeta] --comprobar   y dice en qué se separa cada vector de su foto
//
// Salen de la página de muestra, con datos de mentira: no hace falta tener Steerbar abierto ni se ve
// nada de quien lo usa. Hace falta haber pasado `npm install` en pruebas.
import { createRequire } from 'node:module'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const AQUI = path.dirname(fileURLToPath(import.meta.url)), RAIZ = path.resolve(AQUI, '..')
const { chromium } = createRequire(path.join(RAIZ, 'pruebas/package.json'))('playwright')
const ordenes = process.argv.slice(2), opcion = nombre => ordenes.find(o => o.startsWith('--' + nombre))
const salida = path.resolve(ordenes.find(o => !o.startsWith('--')) ?? path.join(RAIZ, '../capturas-figma')), solo = opcion('solo=')?.slice(7).toLowerCase() ?? ''
const ANCHO = 494, ALTO = 900, ESCALA = 3
// Lo que tarda en verse cada estado desde que se pulsa su botón. Rendimiento necesita dos minutos para llenar su curva
const ESPERA = { 'Contestado en Claude': 2700, 'Una falla': 5200, 'Van saliendo': 5200, 'Otra termina': 3600, 'Hablar': 3000, 'Rendimiento': 125000 }
// Botones que no son un estado: devuelven la tarjeta al de antes, o cambian el fondo de la página
const FUERA = new Set(['Volver', 'Cerrada', 'Juego', 'Claro', 'Oscuro', 'Apagados'])
const limpio = s => s.replace(/[\\/:*?"<>|]/g, '').replace(/\s+/g, ' ').trim()
const dos = v => String(v).padStart(2, '0')
const esc = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;')

const browser = await chromium.launch()
const errores = []
async function abrir({ escala = ESCALA, quieto = true } = {}) {
  const contexto = await browser.newContext({ viewport: { width: 1200, height: ALTO }, deviceScaleFactor: escala, reducedMotion: quieto ? 'reduce' : 'no-preference', locale: 'es-ES', timezoneId: 'Europe/Madrid' })
  const p = await contexto.newPage()
  p.on('pageerror', e => errores.push(String(e)))
  // Lo que en la muestra sale al azar, aquí sale siempre igual: dos tandas se pueden comparar
  await p.addInitScript(() => { let s = 7; Math.random = () => (s = (s * 16807) % 2147483647) / 2147483647 })
  if (quieto) await p.clock.install({ time: new Date('2026-12-28T12:00:00') })
  await p.goto(pathToFileURL(path.join(RAIZ, 'interfaz/index.html')).href)
  // Desde aquí el tiempo solo pasa cuando se le dice: la foto y el vector son del mismo instante
  if (quieto) await p.clock.pauseAt(new Date('2026-12-28T12:00:10'))
  await p.addStyleTag({ content: 'html,body{background:transparent!important}#window{background:none!important}#demo{visibility:hidden}' })
  await p.addScriptTag({ path: path.join(AQUI, 'vectores.js') })
  return p
}

/* ---------- Qué hay que sacar ---------- */

const indice = await abrir()
await indice.clock.runFor(200)
const casos = await indice.evaluate(() => [...document.querySelectorAll('#demo ol')].flatMap((ol, g) => [...ol.children].flatMap((li, f) => [...li.querySelectorAll('button')].map((b, c) => ({
  g, f, c, grupo: ol.previousElementSibling.textContent, numero: li.querySelector('b i')?.textContent ?? '', familia: li.querySelector('b').lastChild.textContent, caso: b.textContent,
})))))
const agentes = await indice.evaluate(() => APPS.map(({ name, color }) => [name, color]))
await indice.context().close()
const cola = casos.filter(x => !FUERA.has(x.caso) && x.familia !== 'La cara' && `${x.grupo} ${x.familia} ${x.caso}`.toLowerCase().includes(solo))
const carpeta = x => `${dos(x.g + 1)} ${limpio(x.grupo)}`
const titulo = x => limpio(`${x.numero ? dos(x.numero) + ' ' : ''}${x.familia} - ${x.caso}`)
for (const x of cola) for (const clase of ['fotos', 'vectores']) fs.mkdirSync(path.join(salida, clase, carpeta(x)), { recursive: true })

/* ---------- Las hojas ---------- */

const letrero = (texto, x, y, talla = 16, tinta = '#1b100c') => `<text fill="${tinta}" xml:space="preserve" style="white-space: pre" font-family="Segoe UI" font-size="${talla}" font-weight="600"><tspan x="${x}" y="${y}">${esc(texto)}</tspan></text>`
// Un estado suelto, sin nada detrás
const lamina = ({ nombre, ancho, alto, body, defs }) => marco(ancho, alto, `<g id="${esc(nombre)}">\n${body}\n</g>`, defs)
const marco = (w, h, cuerpo, defs) => `<svg width="${w}" height="${h}" viewBox="0 0 ${w} ${h}" fill="none" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">\n${cuerpo}\n<defs>\n${defs}\n</defs>\n</svg>\n`
const hoja = (w, h, cuerpo, defs, fondo = '#dcdde1') => marco(w, h, `<rect id="Fondo del tablero" width="${w}" height="${h}" fill="${fondo}"/>\n${cuerpo.join('\n')}`, defs.join('\n'))

/* ---------- Un estado: cada forma, en foto y en vector ---------- */

/* Las tres formas de la tarjeta: abierta, que es como se queda mientras trabajas; con el ratón encima,
   que saca las barras; y recogida en la cara, solo cuando ahí se ve algo propio de ese estado */
const FORMAS = ['', ' (ratón encima)', ' (recogida)']
async function retrato(p, x, forma) {
  // Lo que se está moviendo, en su final. Lo que espera parado, como el relleno de «Siempre», no se toca:
  // con `animations: 'disabled'`, la foto también lo daría por terminado, y sería como pulsarlo
  // Al acabar una puede empezar otra, así que se repite hasta que no quede ninguna
  for (let i = 0; i < 12; i++) {
    const quedaban = await p.evaluate(async () => { const all = document.getAnimations().filter(a => a.playState === 'running' && !(a.timeline instanceof ScrollTimeline)); for (const a of all) { try { a.finish() } catch { a.cancel() } } await null; return all.length })
    if (!quedaban) break
    await p.clock.runFor(60)
  }
  const [arriba, abajo] = await p.evaluate(() => {
    const cajas = [...document.querySelectorAll('.stage>:not(.air),.rail,#context-menu')].filter(e => e.checkVisibility({ opacityProperty: true })).map(e => e.getBoundingClientRect()).filter(r => r.height)
    return [Math.min(...cajas.map(r => r.top)), Math.max(...cajas.map(r => r.bottom))]
  })
  const y = Math.max(0, Math.floor(arriba - 26)), area = { x: 0, y, width: ANCHO, height: Math.min(ALTO, Math.ceil(abajo + 40)) - y }
  const nombre = titulo(x) + FORMAS[forma], foto = await p.screenshot({ clip: area, omitBackground: true })
  const { body, defs } = await p.evaluate(([area, prefijo]) => vectorizar(document.getElementById('stage'), area, prefijo), [area, `e${x.g}_${x.f}_${x.c}_${forma}_`])
  return { x, forma, nombre, ancho: area.width, alto: area.height, body, defs, foto }
}
const hechos = []
async function obrero() {
  for (let x; (x = cola.shift());) {
    const suyos = []
    let fuera = false
    for (const forma of [0, 1, 2]) {
      // El vector deja la página tocada: cada retrato, en una nueva
      const p = await abrir()
      try {
        await p.clock.runFor(200)
        await p.evaluate(([g, f, c]) => document.querySelectorAll('#demo ol')[g].children[f].querySelectorAll('button')[c].click(), [x.g, x.f, x.c])
        await p.clock.runFor(ESPERA[x.caso] ?? 1750)
        if (forma < 2) {
          await p.evaluate(encima => { kept = true; opened = encima; refresh() }, forma === 1)
          await p.clock.runFor(1500)
          // Con un panel abierto las barras ya están fuera: con el ratón encima sería la misma
          if (!forma) fuera = await p.evaluate(() => stage.classList.contains('open'))
          else if (fuera) continue
        } else {
          const clases = await p.evaluate(() => stage.className)
          // La cara sola es igual en casi todos: sus gestos van aparte, y aquí basta con el de «Ocultar»
          if (!/\bclosed\b/.test(clases) || !/\b(presenting|ready)\b/.test(clases) && x.caso !== 'Ocultar') continue
        }
        const uno = await retrato(p, x, forma)
        if (suyos.some(otro => otro.foto.equals(uno.foto))) continue
        suyos.push(uno)
      } catch (e) { errores.push(`${titulo(x)}: ${e.message.split('\n').slice(0, 3).join(' ')}`) }
      finally { await p.context().close() }
    }
    for (const uno of suyos) {
      fs.writeFileSync(path.join(salida, 'fotos', carpeta(x), uno.nombre + '.png'), uno.foto)
      fs.writeFileSync(path.join(salida, 'vectores', carpeta(x), uno.nombre + '.svg'), lamina(uno))
    }
    hechos.push(...suyos)
  }
}
await Promise.all(Array.from({ length: 10 }, obrero))
hechos.sort((a, b) => a.x.g - b.x.g || a.x.f - b.x.f || a.x.c - b.x.c || a.forma - b.forma)

/* ---------- Los gestos de la cara ---------- */

async function cara() {
  const p = await abrir({ escala: 8, quieto: false }), gestos = casos.filter(x => x.familia === 'La cara'), filas = []
  if (!gestos.length || solo && !'la cara'.includes(solo)) return p.context().close()
  fs.mkdirSync(path.join(salida, 'cara'), { recursive: true })
  for (const x of gestos) {
    await p.evaluate(([g, f, c]) => document.querySelectorAll('#demo ol')[g].children[f].querySelectorAll('button')[c].click(), [x.g, x.f, x.c])
    await p.waitForTimeout(150)
    // Las poses que lo cuentan: donde más se separa de la cara en reposo, y al volver
    const poses = await p.evaluate(() => {
      const face = document.getElementById('face'), all = face.getAnimations({ subtree: true }).filter(a => a.effect.target.tagName === 'rect'), long = all[0]?.effect.getTiming().duration
      if (!long) return [0]
      const read = t => { for (const a of all) { a.pause(); a.currentTime = t } return [...face.querySelectorAll('g rect')].flatMap(r => { const s = getComputedStyle(r); return [s.x, s.y, s.width, s.height].map(parseFloat) }) }
      const base = read(0), away = Array.from({ length: 80 }, (_, i) => read(long * i / 80).reduce((sum, v, k) => sum + Math.abs(v - base[k]), 0))
      const peaks = away.map((v, i) => [v, i]).filter(([v, i]) => v > 1.5 && v >= (away[i - 1] ?? 0) && v > (away[i + 1] ?? 0)).sort((a, b) => b[0] - a[0])
      const chosen = []
      for (const [, i] of peaks) if (chosen.length < 3 && chosen.every(j => Math.abs(i - j) > 7)) chosen.push(i)
      return [0, ...chosen.sort((a, b) => a - b).map(i => long * i / 80)]
    })
    const fila = { gesto: x.caso, poses: [] }
    for (const [i, t] of poses.entries()) {
      const area = await p.evaluate(t => {
        const face = document.getElementById('face')
        for (const a of face.getAnimations({ subtree: true })) if (a.effect.target.tagName === 'rect') { a.pause(); a.currentTime = t }
        const r = document.querySelector('.rail').getBoundingClientRect()
        return { x: r.left - 8, y: r.top - 8, width: r.width + 16, height: r.height + 20 }
      }, t)
      const nombre = `${limpio(x.caso)} ${i + 1}`
      await p.screenshot({ path: path.join(salida, 'cara', nombre + '.png'), clip: area, omitBackground: true })
      fila.poses.push({ nombre, area, ...(await p.evaluate(([area, prefijo]) => vectorizar(document.getElementById('rail'), area, prefijo), [area, `c${x.c}_${i}_`])) })
    }
    filas.push(fila)
  }
  await p.context().close()
  let y = 40
  const cuerpo = [], defs = []
  for (const { gesto, poses } of filas) {
    cuerpo.push(letrero(gesto, 40, y + 52, 20))
    poses.forEach((q, i) => { cuerpo.push(`<g id="${esc(q.nombre)}" transform="translate(${260 + i * 110} ${y})">${q.body}</g>`); defs.push(q.defs) })
    y += 104
  }
  fs.writeFileSync(path.join(salida, 'tableros', '00 La cara, gesto a gesto.svg'), hoja(740, y + 20, cuerpo, defs))
}

/* ---------- Los tableros ---------- */

fs.mkdirSync(path.join(salida, 'tableros'), { recursive: true })
for (const g of new Set(hechos.map(h => h.x.g))) {
  const suyos = hechos.filter(h => h.x.g === g), cuerpo = [], defs = []
  let y = 40, ancho = 0
  for (const f of new Set(suyos.map(h => h.x.f))) {
    const fila = suyos.filter(h => h.x.f === f)
    cuerpo.push(letrero(limpio(`${fila[0].x.numero} ${fila[0].x.familia}`), 40, y + 26, 28))
    y += 62
    fila.forEach((h, i) => {
      const x = 40 + i * (ANCHO + 24)
      cuerpo.push(letrero(h.x.caso + ['', ' · con el ratón encima', ' · recogida'][h.forma], x + 82, y + 12), `<g id="${esc(h.nombre)}" transform="translate(${x} ${y + 20})">\n${h.body}\n</g>`)
      defs.push(h.defs)
      ancho = Math.max(ancho, x + ANCHO + 40)
    })
    y += Math.max(...fila.map(h => h.alto)) + 60
  }
  fs.writeFileSync(path.join(salida, 'tableros', carpeta(suyos[0].x) + '.svg'), hoja(ancho, y, cuerpo, defs))
}
await cara()

/* Los colores y las letras que de verdad se usan, contados en todos los estados */
if (!solo) {
  const nombres = {}, largo = c => (c.length === 4 ? '#' + [...c.slice(1)].map(v => v + v).join('') : c).toLowerCase()
  const raiz = fs.readFileSync(path.join(RAIZ, 'interfaz/tarjeta.css'), 'utf8').match(/:root\{([^}]*)\}/)[1]
  for (const [nombre, c] of [...[...raiz.matchAll(/--([\w-]+):\s*(#\w+)/g)].map(([, nombre, c]) => [nombre, c]), ...agentes]) (nombres[largo(c)] ??= []).push(nombre)
  const colores = new Map(), letras = new Map()
  // Las apariencias traen los suyos: aquí, los de la tarjeta de siempre
  for (const h of hechos.filter(h => h.x.familia !== 'Apariencia')) {
    for (const [, c] of h.body.matchAll(/(?:fill|stroke)="(#\w{6})"/g)) colores.set(c, (colores.get(c) ?? 0) + 1)
    for (const [, familia, talla, peso, texto] of h.body.matchAll(/font-family="([^"]+)" font-size="([^"]+)" font-weight="([^"]+)"[^>]*><tspan[^>]*>([^<]+)/g)) {
      const k = [talla, peso, familia].join('|'), v = letras.get(k) ?? { veces: 0, texto: '' }
      v.veces++
      if (texto.length > v.texto.length && texto.length < 34) v.texto = texto
      letras.set(k, v)
    }
  }
  const cuerpo = [letrero('Colores', 40, 66, 28)], conNombre = [...colores].sort((a, b) => !!nombres[b[0]] - !!nombres[a[0]] || b[1] - a[1]).filter(([c, v]) => nombres[c] || v > 6)
  conNombre.forEach(([c, veces], i) => {
    const x = 40 + (i % 8) * 170, y = 100 + Math.floor(i / 8) * 132
    cuerpo.push(`<g id="${c} ${esc((nombres[c] ?? []).join(', '))}"><rect x="${x}" y="${y}" width="150" height="70" rx="14" fill="${c}"/>${letrero((nombres[c] ?? ['—']).join(', ').slice(0, 24), x, y + 90, 13)}${letrero(`${c} · ${veces} veces`, x, y + 108, 12, '#7a6259')}</g>`)
  })
  let y = 100 + Math.ceil(conNombre.length / 8) * 132 + 40
  cuerpo.push(letrero('Letra', 40, y, 28))
  y += 24
  for (const [k, v] of [...letras].sort((a, b) => b[0].split('|')[0] - a[0].split('|')[0] || b[1].veces - a[1].veces)) {
    const [talla, peso, familia] = k.split('|')
    y += Math.max(30, +talla * 1.7)
    cuerpo.push(letrero(`${talla} px · ${peso} · ${familia}`, 40, y, 13, '#7a6259'), `<text fill="#1b100c" xml:space="preserve" style="white-space: pre" font-family="${familia}" font-size="${talla}" font-weight="${peso}"><tspan x="320" y="${y}">${v.texto}</tspan></text>`)
  }
  fs.writeFileSync(path.join(salida, 'tableros', '00 Colores y letra.svg'), hoja(1420, Math.ceil(y + 60), cuerpo, [], '#f4f4f5'))
}

/* ---------- ¿Es el vector igual que la foto? ---------- */

if (opcion('comprobar')) {
  const filas = [], quedan = [...hechos]
  await Promise.all(Array.from({ length: 6 }, async () => { const p = await (await browser.newContext()).newPage(); for (let h; (h = quedan.shift());) await comparar(p, h) }))
  async function comparar(p, h) {
    const svg = lamina(h)
    const r = await p.evaluate(async ([svg, foto, w, h, k]) => {
      const pinta = async src => { const i = new Image(); i.src = src; await i.decode(); const c = Object.assign(document.createElement('canvas'), { width: w * k, height: h * k }), x = c.getContext('2d', { willReadFrequently: true }); x.fillStyle = '#7d8590'; x.fillRect(0, 0, w * k, h * k); x.drawImage(i, 0, 0, w * k, h * k); return x.getImageData(0, 0, w * k, h * k).data }
      const a = await pinta('data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg)), b = await pinta('data:image/png;base64,' + foto)
      let malos = 0, x0 = 1e9, y0 = 1e9, x1 = -1, y1 = -1
      const cuadros = new Map()
      for (let i = 0; i < a.length; i += 4) if (Math.max(Math.abs(a[i] - b[i]), Math.abs(a[i + 1] - b[i + 1]), Math.abs(a[i + 2] - b[i + 2])) > 56) {
        malos++
        const q = i / 4, x = (q % (w * k)) / k, y = Math.floor(q / (w * k)) / k, c = Math.floor(x / 16) + ',' + Math.floor(y / 16)
        cuadros.set(c, (cuadros.get(c) ?? 0) + 1)
        x0 = Math.min(x0, x); y0 = Math.min(y0, y); x1 = Math.max(x1, x); y1 = Math.max(y1, y)
      }
      const [peor] = [...cuadros].sort((m, n) => n[1] - m[1]), junto = Object.assign(document.createElement('canvas'), { width: w * 4, height: h * 2 }), lienzo = junto.getContext('2d')
      for (const [src, x] of [['data:image/png;base64,' + foto, 0], ['data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg), w * 2]]) { const i = new Image(); i.src = src; await i.decode(); lienzo.fillStyle = '#7d8590'; lienzo.fillRect(x, 0, w * 2, h * 2); lienzo.drawImage(i, x, 0, w * 2, h * 2) }
      return { junto: junto.toDataURL('image/png').slice(22), malos, peor: peor ? peor[0].split(',').map(v => v * 16).join(',') + ' (' + Math.round(peor[1] / (16 * 16 * k * k) * 100) + ' %)' : '' }
    }, [svg, h.foto.toString('base64'), h.ancho, h.alto, ESCALA])
    filas.push({ junto: r.junto, estado: h.nombre, 'distinto ‰': +(r.malos / (h.ancho * h.alto * ESCALA ** 2) * 1000).toFixed(2), peor: r.peor })
  }
  filas.sort((a, b) => b['distinto ‰'] - a['distinto ‰'])
  // De los que más se separan, la foto y el vector lado a lado
  fs.mkdirSync(path.join(salida, 'comprobar'), { recursive: true })
  filas.slice(0, 12).forEach((f, i) => fs.writeFileSync(path.join(salida, 'comprobar', `${dos(i + 1)} ${f.estado}.png`), Buffer.from(f.junto, 'base64')))
  console.table(filas.slice(0, 25).map(({ junto, ...f }) => f))
  console.log('Media:', +(filas.reduce((s, f) => s + f['distinto ‰'], 0) / filas.length).toFixed(3), '‰ de los puntos')
}

await browser.close()
console.log(`${hechos.length} retratos en ${salida}` + (errores.length ? `, con ${errores.length} errores` : ''))
for (const e of [...new Set(errores)].slice(0, 15)) console.log(' -', e)
if (errores.length) process.exitCode = 1
