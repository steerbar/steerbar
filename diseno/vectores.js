/* Pasa a SVG lo que se ve en la tarjeta, para abrirlo en Figma y retocarlo: los textos son textos, las
   formas son formas y cada capa lleva su nombre. Lo usa capturas.mjs, dentro de la página de muestra.

   Solo escribe lo que Figma entiende al importar: rectángulos y trazos con sus medidas ya puestas,
   sombras como las que exporta él y nada de hojas de estilo. Al terminar, la página queda tocada
   (lo girado, derecho; los cuadros de escribir, cambiados por texto): hay que cerrarla. */
window.vectorizar = async (root, area, prefix = '') => {
  const defs = [], NS = 'http://www.w3.org/1999/xhtml'
  let serial = 0
  const id = kind => `${prefix}${kind}${++serial}`
  const n = v => String(+(+v).toFixed(2))
  const esc = s => String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
  const style = (e, pseudo) => getComputedStyle(e, pseudo)

  /* ---------- Los nombres de las capas ---------- */

  const NAMES = [
    ['#tabs', 'Pestañas'], ['.tab.on', 'Pestaña abierta'], ['.tab', 'Pestaña'], ['#add', 'Añadir'], ['#others', 'Más pestañas'], ['#approvals', 'Permisos de subagentes'],
    ['#core', 'Tarjeta'], ['.halo', 'Resplandor'], ['.head', 'Título'], ['#pin-position', 'Chincheta'], ['#msg', 'Aviso'], ['#said', 'Lo que dice'], ['#shot', 'Captura'],
    ['#tasks', 'Plan'], ['.foot', 'Pie'], ['.now-line', 'Qué hace ahora'], ['.facts', 'Tiempo y uso'], ['#rail', 'Barra de agentes'], ['#face', 'Cara'], ['#apps>button', 'Agente'],
    ['#usage', 'Anillo de contexto'], ['#context-menu', 'Menú del anillo'], ['#hide', 'Ocultar'], ['#quick', 'Crear'], ['#lower', 'Barra de escribir'], ['#shots', 'Botón de capturas'], ['#dictate', 'Botón de dictar'],
    ['.chat', 'Cuadro de escribir'], ['#detail', 'Panel'], ['.detail header', 'Cabecera del panel'], ['.cmd', 'Comando'], ['.acts', 'Botones'], ['.option', 'Opción'], ['.next', 'Siguiente'],
    ['.bubble', 'Mensaje'], ['.finish', 'Resultado'], ['.seal', 'Sello'], ['.strip', 'Miniaturas'], ['.entry', 'Fila'], ['.pref-row', 'Preferencia'], ['.meter', 'Medidor'], ['.curve', 'Curva'],
    ['.legend', 'Leyenda'], ['.bar', 'Reparto'], ['.swatch', 'Muestra'], ['.mark', 'Marca'], ['.dot', 'Punto'], ['.asks', 'Opciones'], ['.nothing', 'Vacío'], ['.stats', 'Cifras'], ['.wide', 'Botón'],
  ]
  function nameOf(e) {
    if (e === root) return 'Steerbar'
    if (e.classList.contains('task')) return 'Punto · ' + (e.querySelector('.text')?.textContent ?? '').slice(0, 28)
    if (e.closest('#apps') && e.tagName === 'BUTTON') return 'Agente · ' + (e.title || e.ariaLabel || e.id).split(' · ')[0]
    if (e.tagName === 'BUTTON' && !e.id && e.textContent.trim()) return 'Botón · ' + e.textContent.trim().slice(0, 28)
    return NAMES.find(([selector]) => e.matches(selector))?.[1] ?? ''
  }

  /* ---------- Colores ---------- */

  const probe = Object.assign(document.createElement('canvas'), { width: 1, height: 1 }).getContext('2d', { willReadFrequently: true })
  const known = new Map()
  /* De cualquier forma de escribir un color a [#rrggbb, opacidad] */
  function color(text) {
    if (known.has(text)) return known.get(text)
    const inside = text.slice(text.indexOf('(') + 1, -1), slash = inside.split('/')
    let alpha = 1
    if (text === 'transparent') alpha = 0
    else if (slash.length > 1) alpha = parseFloat(slash[1]) / (slash[1].includes('%') ? 100 : 1)
    else if (/^(rgb|hsl)a?\(/.test(text) && inside.split(',').length === 4) alpha = parseFloat(inside.split(',')[3])
    probe.fillStyle = '#000'
    probe.fillStyle = alpha ? `rgb(from ${text} r g b / 1)` : '#000'
    probe.fillRect(0, 0, 1, 1)
    const hex = '#' + [...probe.getImageData(0, 0, 1, 1).data].slice(0, 3).map(v => v.toString(16).padStart(2, '0')).join('')
    known.set(text, [hex, alpha])
    return [hex, alpha]
  }
  const paint = (what, text) => { const [hex, a] = color(text); return `${what}="${hex}"` + (a < 1 ? ` ${what}-opacity="${+a.toFixed(3)}"` : '') }
  /* Parte por las comas que no van dentro de un paréntesis */
  function split(text, by = ',') {
    const out = ['']
    let deep = 0
    for (const c of text) {
      if (c === '(') deep++
      if (c === ')') deep--
      if (c === by && !deep) out.push('')
      else out[out.length - 1] += c
    }
    return out.map(s => s.trim()).filter(Boolean)
  }

  /* ---------- Formas ---------- */

  /* El navegador pinta cada caja en píxeles enteros. Así salen igual que en la app, y con números limpios */
  const box = r => { const [x, y] = [Math.round(r.left), Math.round(r.top)]; return { x: x - area.x, y: y - area.y, w: Math.max(r.width && 1, Math.round(r.right) - x), h: Math.max(r.height && 1, Math.round(r.bottom) - y) } }
  /* Las esquinas de una caja, con el recorte que hace el navegador si no caben */
  function corners(cs, w, h) {
    const r = ['TopLeft', 'TopRight', 'BottomRight', 'BottomLeft'].map(k => {
      const [a, b = a] = cs[`border${k}Radius`].split(' ')
      return Math.min(a.endsWith('%') ? parseFloat(a) / 100 * w : parseFloat(a), b.endsWith('%') ? parseFloat(b) / 100 * h : parseFloat(b))
    })
    const f = Math.min(1, w / (r[0] + r[1] || 1), h / (r[1] + r[2] || 1), w / (r[2] + r[3] || 1), h / (r[3] + r[0] || 1))
    return r.map(v => v * f)
  }
  const grow = (b, by) => ({ x: b.x - by, y: b.y - by, w: b.w + 2 * by, h: b.h + 2 * by })
  const outline = ({ x, y, w, h }, [a, b, c, d]) => {
    const arc = (r, px, py) => (r > .01 ? `A${n(r)} ${n(r)} 0 0 1 ${n(px)} ${n(py)}` : '')
    return `M${n(x + a)} ${n(y)}H${n(x + w - b)}${arc(b, x + w, y + b)}V${n(y + h - c)}${arc(c, x + w - c, y + h)}H${n(x + d)}${arc(d, x, y + h - d)}V${n(y + a)}${arc(a, x + a, y)}Z`
  }
  /* Un rectángulo mientras se pueda: en Figma se le cambian las esquinas con un número */
  function shape(b, r, attributes) {
    if (r.every(v => Math.abs(v - r[0]) < .05)) return `<rect x="${n(b.x)}" y="${n(b.y)}" width="${n(b.w)}" height="${n(b.h)}"${r[0] > .01 ? ` rx="${n(r[0])}"` : ''} ${attributes}/>`
    return `<path d="${outline(b, r)}" ${attributes}/>`
  }

  /* Las sombras de fuera, con la misma receta con la que las exporta Figma: así vuelve a leerlas como efecto */
  function shadows(b, list) {
    const key = id('sombra'), far = Math.max(...list.map(s => s.blur * 1.5 + Math.abs(s.x) + Math.abs(s.y) + Math.max(0, s.spread)))
    const alpha = '0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 127 0'
    let last = 'vacio'
    const steps = list.map((s, i) => {
      const [hex, a] = color(s.color), rgb = [1, 3, 5].map(k => +(parseInt(hex.slice(k, k + 2), 16) / 255).toFixed(4)), name = 'efecto' + (i + 1), under = last
      last = name
      return `<feColorMatrix in="SourceAlpha" type="matrix" values="${alpha}" result="borde"/>`
        + (s.spread ? `<feMorphology radius="${n(Math.abs(s.spread))}" operator="${s.spread < 0 ? 'erode' : 'dilate'}" in="SourceAlpha" result="${name}"/>` : '')
        + `<feOffset dx="${n(s.x)}" dy="${n(s.y)}"/><feGaussianBlur stdDeviation="${n(s.blur / 2)}"/><feComposite in2="borde" operator="out"/>`
        + `<feColorMatrix type="matrix" values="0 0 0 0 ${rgb[0]} 0 0 0 0 ${rgb[1]} 0 0 0 0 ${rgb[2]} 0 0 0 ${+a.toFixed(3)} 0"/><feBlend mode="normal" in2="${under}" result="${name}"/>`
    })
    const f = grow(b, far)
    defs.push(`<filter id="${key}" x="${n(f.x)}" y="${n(f.y)}" width="${n(f.w)}" height="${n(f.h)}" filterUnits="userSpaceOnUse" color-interpolation-filters="sRGB"><feFlood flood-opacity="0" result="vacio"/>${steps.join('')}<feBlend mode="normal" in="SourceGraphic" in2="${last}" result="shape"/></filter>`)
    return ` filter="url(#${key})"`
  }
  function shadowList(text) {
    if (!text || text === 'none') return []
    return split(text).map(one => {
      const inset = /\binset\b/.test(one), tint = one.match(/^(?:[a-z-]+\([^)]*\)|#\w+)/)?.[0] ?? 'transparent'
      const [x = 0, y = 0, blur = 0, spread = 0] = one.slice(tint.length).match(/-?[\d.]+(?:e-?\d+)?px/g)?.map(parseFloat) ?? []
      return { x, y, blur, spread, color: tint, inset }
    }).filter(s => color(s.color)[1] > .004)
  }
  /* Aquí el difuminado se dice de otra manera que en `box-shadow`: es el doble */
  const dropped = cs => [...cs.filter.matchAll(/drop-shadow\(((?:[^()]|\([^)]*\))*)\)/g)].flatMap(m => shadowList(m[1])).map(s => ({ ...s, blur: s.blur * 2 }))

  /* ---------- Fondos que no son de un color ---------- */

  /* Una medida con cuentas dentro («max(60%, 100% - 16px)»), en píxeles */
  const measure = (text, whole) => Function(`return ${text.replace(/calc\(/g, '(').replace(/\b(max|min)\(/g, 'Math.$1(').replace(/(-?[\d.]+)%/g, (_, v) => `(${v}*${whole}/100)`).replace(/px/g, '')}`)()
  function stopsOf(parts, long) {
    const list = parts.map(part => {
      const tint = part.match(/^(?:[a-z-]+\((?:[^()]|\([^)]*\))*\)|#\w+|transparent)/)[0], at = split(part.slice(tint.length).trim(), ' ')
      return { tint, at: at.length ? measure(at.join(' '), long) / long : null }
    })
    list[0].at ??= 0
    list.at(-1).at ??= 1
    list.forEach((s, i) => { if (s.at == null) { const next = list.findIndex((x, j) => j > i && x.at != null); s.at = list[i - 1].at + (list[next].at - list[i - 1].at) / (next - i + 1) } })
    return list
  }
  /* Un degradado recto y sin repetir, como el de Figma; de lo demás se hace una foto */
  function gradient(image, b) {
    const m = image.match(/^linear-gradient\((.*)\)$/s)
    if (!m || split(image).length > 1) return ''
    let parts = split(m[1]), angle = 180
    if (/deg$/.test(parts[0])) angle = parseFloat(parts.shift())
    else if (parts[0].startsWith('to ')) angle = { top: 0, right: 90, bottom: 180, left: 270 }[parts.shift().slice(3)] ?? 180
    const a = angle * Math.PI / 180, long = Math.abs(b.w * Math.sin(a)) + Math.abs(b.h * Math.cos(a)), dx = Math.sin(a) * long / 2, dy = -Math.cos(a) * long / 2, cx = b.x + b.w / 2, cy = b.y + b.h / 2, key = id('degradado')
    const stops = stopsOf(parts, long).map(s => { const [hex, alpha] = color(s.tint); return `<stop offset="${+Math.min(1, Math.max(0, s.at)).toFixed(4)}" stop-color="${hex}"${alpha < 1 ? ` stop-opacity="${+alpha.toFixed(3)}"` : ''}/>` })
    defs.push(`<linearGradient id="${key}" x1="${n(cx - dx)}" y1="${n(cy - dy)}" x2="${n(cx + dx)}" y2="${n(cy + dy)}" gradientUnits="userSpaceOnUse">${stops.join('')}</linearGradient>`)
    return key
  }
  const loaded = src => new Promise((ok, no) => { const i = new Image(); i.onload = () => ok(i); i.onerror = no; i.src = src })
  /* Un relleno de imagen, que Figma lee como tal */
  function fillWith(canvas) {
    const key = id('foto')
    defs.push(`<pattern id="${key}" patternContentUnits="objectBoundingBox" width="1" height="1"><use xlink:href="#${key}i" transform="scale(${1 / canvas.width} ${1 / canvas.height})"/></pattern><image id="${key}i" width="${canvas.width}" height="${canvas.height}" preserveAspectRatio="none" xlink:href="${canvas.toDataURL('image/png')}"/>`)
    return `fill="url(#${key})"`
  }
  async function photograph(cs, b) {
    const w = Math.ceil(b.w), h = Math.ceil(b.h), copy = document.createElement('div')
    copy.setAttribute('xmlns', NS)
    copy.style.cssText = `box-sizing:border-box;width:${b.w}px;height:${b.h}px;background-image:${cs.backgroundImage};background-size:${cs.backgroundSize};background-position:${cs.backgroundPosition};background-repeat:${cs.backgroundRepeat}`
    if (cs.maskImage !== 'none') copy.style.cssText += `;mask-image:${cs.maskImage};mask-size:${cs.maskSize};mask-position:${cs.maskPosition};mask-repeat:${cs.maskRepeat}`
    const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="${h}"><foreignObject width="100%" height="100%">${new XMLSerializer().serializeToString(copy)}</foreignObject></svg>`
    const image = await loaded('data:image/svg+xml,' + encodeURIComponent(svg)), canvas = Object.assign(document.createElement('canvas'), { width: w * 3, height: h * 3 })
    canvas.getContext('2d').drawImage(image, 0, 0, w * 3, h * 3)
    return fillWith(canvas)
  }

  /* ---------- La caja de un elemento: sombra, fondo y borde ---------- */

  async function boxOf(e, cs, out, extra = []) {
    const b = box(e.getBoundingClientRect())
    if (b.w < .1 || b.h < .1) return
    const r = corners(cs, b.w, b.h), list = shadowList(cs.boxShadow), outer = [...list.filter(s => !s.inset), ...extra], soft = outer.filter(s => s.blur), image = cs.backgroundImage
    for (const s of outer.filter(s => !s.blur)) out.push(shape({ ...grow(b, s.spread), x: b.x - s.spread + s.x, y: b.y - s.spread + s.y }, r.map(v => (v ? Math.max(0, v + s.spread) : 0)), paint('fill', s.color)))
    const solid = color(cs.backgroundColor)[1] > .004
    if (solid) out.push(shape(b, r, paint('fill', cs.backgroundColor) + (soft.length ? shadows(b, soft) : '')))
    // Una caja sin fondo también da sombra, pero solo por fuera: aquí, el resplandor que queda detrás de la tarjeta
    else for (const s of soft) {
      const key = id('resplandor'), f = grow(b, s.spread + s.blur * 1.5)
      defs.push(`<filter id="${key}" x="${n(f.x)}" y="${n(f.y)}" width="${n(f.w)}" height="${n(f.h)}" filterUnits="userSpaceOnUse" color-interpolation-filters="sRGB"><feFlood flood-opacity="0" result="vacio"/><feBlend mode="normal" in="SourceGraphic" in2="vacio" result="shape"/><feGaussianBlur stdDeviation="${n(s.blur / 2)}"/></filter>`)
      out.push(shape(grow(b, s.spread), r.map(v => v + s.spread), paint('fill', s.color) + ` filter="url(#${key})"`))
    }
    if (image !== 'none' && !/^url\(/.test(image)) {
      const key = cs.maskImage === 'none' && gradient(image, b)
      out.push(shape(b, r, key ? `fill="url(#${key})"` : await photograph(cs, b)))
    }
    for (const s of list.filter(s => s.inset)) {
      const inner = { x: b.x + s.x + s.spread, y: b.y + s.y + s.spread, w: b.w - 2 * s.spread, h: b.h - 2 * s.spread }
      if (!s.x && !s.y) out.push(shape(grow(b, -s.spread / 2), r.map(v => Math.max(0, v - s.spread / 2)), `fill="none" ${paint('stroke', s.color)} stroke-width="${n(s.spread)}"`))
      else {
        // Lo que asoma por un lado: una raya arriba, o los cantos de una pestaña
        const left = Math.max(b.x, inner.x), top = Math.max(b.y, inner.y), right = Math.min(b.x + b.w, inner.x + inner.w), low = Math.min(b.y + b.h, inner.y + inner.h)
        const key = id('recorte')
        defs.push(`<clipPath id="${key}">${shape(b, r, '')}</clipPath>`)
        const strips = [[b.x, b.y, b.w, top - b.y], [b.x, low, b.w, b.y + b.h - low], [b.x, b.y, left - b.x, b.h], [right, b.y, b.x + b.w - right, b.h]].filter(([, , w, h]) => w > .05 && h > .05)
        if (strips.length) out.push(`<g clip-path="url(#${key})">${strips.map(([x, y, w, h]) => `<rect x="${n(x)}" y="${n(y)}" width="${n(w)}" height="${n(h)}" ${paint('fill', s.color)}/>`).join('')}</g>`)
      }
    }
    border(b, r, cs, out)
  }
  function border(b, r, cs, out) {
    const side = k => ({ w: parseFloat(cs[`border${k}Width`]), tint: cs[`border${k}Color`], line: cs[`border${k}Style`] })
    const all = ['Top', 'Right', 'Bottom', 'Left'].map(side).map(s => (s.line === 'none' || color(s.tint)[1] < .004 ? { ...s, w: 0 } : s))
    if (all.every(s => s.w > 0)) out.push(shape(grow(b, -all[0].w / 2), r.map(v => Math.max(0, v - all[0].w / 2)), `fill="none" ${paint('stroke', all[0].tint)} stroke-width="${n(all[0].w)}"`))
    else all.forEach((s, i) => {
      if (!s.w) return
      const [x, y, w, h] = [[b.x, b.y, b.w, s.w], [b.x + b.w - s.w, b.y, s.w, b.h], [b.x, b.y + b.h - s.w, b.w, s.w], [b.x, b.y, s.w, b.h]][i]
      out.push(`<rect x="${n(x)}" y="${n(y)}" width="${n(w)}" height="${n(h)}" ${paint('fill', s.tint)}/>`)
    })
  }

  /* El papel son tres trozos para que crezca sin animar la altura. En Figma es una sola forma */
  function paper(e, out) {
    const parts = [...e.children], [first, last] = [parts[0], parts.at(-1)], a = box(first.getBoundingClientRect()), z = box(last.getBoundingClientRect()), cs = style(last)
    const whole = { x: a.x, y: a.y, w: a.w, h: z.y + z.h - a.y }, top = corners(style(first), a.w, a.h), low = corners(cs, z.w, z.h), r = [top[0], top[1], low[2], low[3]]
    const under = shadowList(cs.boxShadow).filter(s => !s.inset && s.blur)
    if (under.length) out.push(`<g id="Sombra">${shape(z, low, paint('fill', cs.backgroundColor) + shadows(z, under))}</g>`)
    out.push(shape(whole, r, `id="Fondo" ${paint('fill', cs.backgroundColor)}`))
    const art = first.querySelector('[data-pseudo="::before"]')
    const edge = first.querySelector('[data-pseudo="::after"]')
    return { art, edge, whole, r }
  }

  /* ---------- Textos ---------- */

  const ruler = document.createElement('canvas').getContext('2d')
  const fontOf = cs => `${cs.fontStyle} ${cs.fontWeight} ${cs.fontSize} ${cs.fontFamily}`
  function text(node, clip, out) {
    const e = node.parentElement, cs = style(e), whole = node.data
    if (!whole.trim() || cs.visibility === 'hidden') return
    const range = document.createRange(), lines = []
    let line = null
    for (let i = 0; i < whole.length;) {
      const long = whole.codePointAt(i) > 0xffff ? 2 : 1, mark = whole.slice(i, i + long)
      range.setStart(node, i)
      range.setEnd(node, i + long)
      i += long
      const r = [...range.getClientRects()].findLast(x => x.width > 0)
      if (!r || mark === '\n') continue
      if (!line || Math.abs(r.top - line.top) > r.height / 2) lines.push(line = { top: r.top, bottom: r.bottom, left: r.left, chars: [] })
      line.chars.push([mark, r.right])
    }
    // Los puntos suspensivos los pone el navegador al pintar: aquí hay que volver a ponerlos
    const holder = e.closest('*') && [...function* up(x) { for (; x && x !== root; x = x.parentElement) yield x }(e)].find(x => { const s = style(x); return s.textOverflow === 'ellipsis' && s.overflowX !== 'visible' && s.whiteSpace === 'nowrap' || s.webkitLineClamp !== 'none' && s.webkitLineClamp })
    ruler.font = fontOf(cs)
    let kept = lines
    if (holder) {
      const s = style(holder), h = holder.getBoundingClientRect(), edge = h.right - parseFloat(s.paddingRight) - parseFloat(s.borderRightWidth), dots = ruler.measureText('…').width
      kept = lines.filter(l => l.top < h.bottom - 3 && l.left < edge)
      const cut = l => { const fits = l.chars.filter(([, right]) => right <= edge - dots + .3); l.chars = [...fits, ['…', 0]] }
      const last = kept.at(-1)
      if (last && kept.length < lines.length) { if (last.chars.at(-1)[1] > edge - dots) cut(last); else last.chars.push(['…', 0]) }
      else for (const l of kept) if (l.chars.at(-1)[1] > edge + .6) cut(l)
    }
    const { fontBoundingBoxAscent: up, fontBoundingBoxDescent: down } = ruler.measureText('x')
    for (const l of kept) {
      const value = l.chars.map(([c]) => c).join('').trimEnd()
      if (!value.trim() || l.bottom < clip.top + 2 || l.top > clip.bottom - 2 || l.left > clip.right) continue
      const tall = Math.round(up) + Math.round(down), base = Math.abs(l.bottom - l.top - tall) < 1.5 ? Math.round(l.top) + Math.round(up) : l.top + (l.bottom - l.top - up - down) / 2 + up
      write(value, l.left - area.x, base - area.y, cs, out)
    }
  }
  function write(value, x, y, cs, out, anchor = '') {
    // «monospace» no es una letra, es «la que tenga el sistema». En Windows, Consolas
    const family = cs.fontFamily.split(',')[0].replace(/["']/g, '').replace(/^monospace$/, 'Consolas'), spacing = parseFloat(cs.letterSpacing) || 0
    const more = (cs.textDecorationLine.includes('underline') ? ' text-decoration="underline"' : '') + (spacing ? ` letter-spacing="${n(spacing)}"` : '') + (cs.fontStyle === 'italic' ? ' font-style="italic"' : '')
    out.push(`<text ${paint('fill', cs.color)} xml:space="preserve" style="white-space: pre" font-family="${esc(family)}" font-size="${n(parseFloat(cs.fontSize))}" font-weight="${cs.fontWeight}"${more}${anchor}><tspan x="${n(x)}" y="${n(y)}">${esc(value)}</tspan></text>`)
  }

  /* ---------- Dibujos ---------- */

  /* Lleva un trazo a su sitio y a su tamaño, sin dejarle una transformación encima */
  function move(d, k, dx, dy) {
    const out = [], take = /([a-zA-Z])|(-?(?:\d+\.?\d*|\.\d+)(?:e[-+]?\d+)?)/g, tokens = [...d.matchAll(take)].map(m => m[0])
    const count = { m: 2, l: 2, h: 1, v: 1, c: 6, s: 4, q: 4, t: 2, a: 7, z: 0 }
    let i = 0, command = '', first = true
    while (i < tokens.length) {
      if (/[a-zA-Z]/.test(tokens[i])) command = tokens[i++]
      const low = command.toLowerCase(), relative = command === low && !(first && low === 'm'), size = count[low], v = []
      while (v.length < size) {
        // Las dos banderas de un arco pueden ir pegadas a lo que sigue
        if (low === 'a' && (v.length === 3 || v.length === 4) && tokens[i].length > 1 && /^[01]/.test(tokens[i])) { v.push(+tokens[i][0]); tokens[i] = tokens[i].slice(1); continue }
        v.push(+tokens[i++])
      }
      const X = x => x * k + (relative ? 0 : dx), Y = y => y * k + (relative ? 0 : dy)
      let w
      if (low === 'h') w = [X(v[0])]
      else if (low === 'v') w = [Y(v[0])]
      else if (low === 'a') w = [v[0] * k, v[1] * k, v[2], v[3], v[4], X(v[5]), Y(v[6])]
      else w = v.map((x, j) => (j % 2 ? Y(x) : X(x)))
      out.push((relative ? low : command.toUpperCase()) + w.map(x => +x.toFixed(3)).join(' '))
      if (low === 'm') command = relative ? 'l' : 'L'
      first = false
      if (!size && !/[a-zA-Z]/.test(tokens[i] ?? 'a')) break
    }
    return out.join('')
  }
  function drawing(svg, out) {
    const size = svg.getBoundingClientRect(), view = svg.viewBox.baseVal, own = !!view?.width, left = Math.round(size.left) - area.x, top = Math.round(size.top) - area.y
    // `m`, por si se estira más de un lado que de otro
    const m = own ? { a: size.width / view.width, d: size.height / view.height } : { a: 1, d: 1 }, k = Math.min(m.a, m.d)
    if (svg.getAttribute('preserveAspectRatio') !== 'none') m.a = m.d = k
    const start = own ? { k, x: left + (size.width - view.width * k) / 2 - view.x * k, y: top + (size.height - view.height * k) / 2 - view.y * k } : { k: 1, x: left, y: top }
    ;(function draw(e, at) {
      for (const c of e.children) {
        const cs = style(c), tag = c.tagName.toLowerCase()
        if (cs.display === 'none' || +cs.opacity === 0) continue
        if (tag === 'use') {
          const target = document.querySelector(c.getAttribute('href'))
          if (target) draw(target, { ...at, k: at.k * size.width / (at.k * target.viewBox.baseVal.width), like: style(svg) })
          continue
        }
        let here = at
        const t = c.transform?.baseVal
        if (t?.length) { const q = t.consolidate().matrix; if (Math.abs(q.b) < 1e-6 && Math.abs(q.a - q.d) < 1e-6) here = { ...at, k: at.k * q.a, x: at.x + q.e * at.k, y: at.y + q.f * at.k }; else here = { ...at, turn: Math.atan2(q.b, q.a) } }
        if (tag === 'g') { draw(c, here); continue }
        // Lo de un símbolo toma el color de quien lo usa
        const from = here.like ? { fill: here.like.fill, stroke: here.like.stroke, strokeWidth: here.like.strokeWidth, strokeLinecap: here.like.strokeLinecap, strokeLinejoin: here.like.strokeLinejoin, strokeDasharray: 'none', strokeDashoffset: '0' } : cs
        const { k, x, y } = here, num = a => c[a].baseVal.value
        if (tag === 'text') { const a = c.x.baseVal[0]?.value ?? 0, b = c.y.baseVal[0]?.value ?? 0; const w = { fontFamily: cs.fontFamily, fontSize: parseFloat(cs.fontSize) * k + 'px', fontWeight: cs.fontWeight, color: cs.fill === 'none' ? cs.color : cs.fill, letterSpacing: '0', textDecorationLine: '', fontStyle: 'normal' }; write(c.textContent, x + a * k, y + b * k, w, out, cs.textAnchor === 'middle' ? ' text-anchor="middle"' : ''); continue }
        const shown = v => v !== 'none' && color(v)[1] > .004, width = parseFloat(from.strokeWidth) * k
        let ink = (shown(from.fill) ? paint('fill', from.fill) : 'fill="none"')
        const stroked = shown(from.stroke) && width > .01
        if (stroked) ink += ` ${paint('stroke', from.stroke)} stroke-width="${n(cs.vectorEffect === 'non-scaling-stroke' ? parseFloat(from.strokeWidth) : width)}" stroke-linecap="${from.strokeLinecap}" stroke-linejoin="${from.strokeLinejoin}"`
        if (+cs.opacity < 1) ink += ` opacity="${+(+cs.opacity).toFixed(3)}"`
        // Trazos a medio dibujar: los que no se ven, fuera; de un aro, solo su trozo
        let part = 1
        if (from.strokeDasharray !== 'none') {
          const [dash, gap = dash] = from.strokeDasharray.split(/[ ,]+/).map(parseFloat), total = c.pathLength?.baseVal || c.getTotalLength?.() || 1, shift = parseFloat(from.strokeDashoffset) || 0
          part = shift >= dash ? 0 : Math.min(1, (dash - Math.max(0, shift)) / total)
          if (gap === 0) part = 1
        }
        if (part < .002 && !shown(from.fill)) continue
        if (tag === 'circle') {
          const cx = x + num('cx') * k, cy = y + num('cy') * k, r = num('r') * k
          if (part > .998) out.push(`<circle cx="${n(cx)}" cy="${n(cy)}" r="${n(r)}" ${ink}/>`)
          else {
            const a = here.turn ?? 0, z = a + part * 2 * Math.PI
            out.push(`<path d="M${n(cx + r * Math.cos(a))} ${n(cy + r * Math.sin(a))}A${n(r)} ${n(r)} 0 ${part > .5 ? 1 : 0} 1 ${n(cx + r * Math.cos(z))} ${n(cy + r * Math.sin(z))}" ${ink}/>`)
          }
        } else if (tag === 'rect') {
          const css = a => parseFloat(cs[a]), rx = css('rx') || css('ry') || 0
          out.push(shape({ x: x + css('x') * k, y: y + css('y') * k, w: css('width') * k, h: css('height') * k }, [rx, rx, rx, rx].map(v => Math.min(v * k, css('width') * k / 2, css('height') * k / 2)), ink))
        } else if (tag === 'path') {
          const d = c.getAttribute('d')
          if (!d) continue
          // El dibujo de una curva se estira más de un lado que de otro
          if (Math.abs(m.a - m.d) > 1e-3) out.push(`<path d="${d.replace(/(-?[\d.]+)[ ,](-?[\d.]+)/g, (_, a, b) => `${n((a - view.x) * m.a + left)} ${n((b - view.y) * m.d + top)}`)}" ${ink}/>`)
          else if (part > .002) out.push(`<path d="${move(d, k, x, y)}" ${ink}${cs.fillRule === 'evenodd' ? ' fill-rule="evenodd" clip-rule="evenodd"' : ''}/>`)
        } else if (tag === 'ellipse') out.push(`<ellipse cx="${n(x + num('cx') * k)}" cy="${n(y + num('cy') * k)}" rx="${n(num('rx') * k)}" ry="${n(num('ry') * k)}" ${ink}/>`)
        else if (tag === 'line') out.push(`<path d="M${n(x + num('x1') * k)} ${n(y + num('y1') * k)}L${n(x + num('x2') * k)} ${n(y + num('y2') * k)}" ${ink}/>`)
        else if (tag === 'polyline' || tag === 'polygon') out.push(`<path d="M${[...c.points].map(p => `${n(x + p.x * k)} ${n(y + p.y * k)}`).join('L')}${tag === 'polygon' ? 'Z' : ''}" ${ink}/>`)
      }
    })(svg, start)
  }

  /* El dibujo de un plugin llega como archivo. Se pone dentro, con el color que le toque */
  async function glyph(e, cs, out) {
    const url = cs.getPropertyValue('--icon').match(/url\("?([^")]+)"?\)/)?.[1]
    if (!url) return
    const holder = document.createElement('div'), r = e.getBoundingClientRect()
    holder.innerHTML = await (await fetch(url)).text()
    const svg = holder.querySelector('svg')
    if (!svg) return
    if (!svg.getAttribute('viewBox')) svg.setAttribute('viewBox', `0 0 ${parseFloat(svg.getAttribute('width')) || 24} ${parseFloat(svg.getAttribute('height')) || 24}`)
    // Sin los estilos de la página, que son los de sus propios iconos
    const shadow = Object.assign(document.createElement('div'), { style: `position:fixed;left:${r.left}px;top:${r.top}px;width:${r.width}px;height:${r.height}px;color:${cs.color}` })
    document.body.append(shadow)
    Object.assign(svg.style, { display: 'block', width: r.width + 'px', height: r.height + 'px' })
    shadow.attachShadow({ mode: 'open' }).append(svg)
    drawing(svg, out)
    shadow.remove()
  }

  async function picture(e, cs, out) {
    const r = e.getBoundingClientRect(), b = box(r), w = e.naturalWidth || e.width, h = e.naturalHeight || e.height
    if (!w || b.w < 1) return
    const canvas = Object.assign(document.createElement('canvas'), { width: Math.round(b.w * 2), height: Math.round(b.h * 2) }), k = (cs.objectFit === 'contain' ? Math.min : Math.max)(b.w / w, b.h / h) * 2
    const wide = cs.objectFit === 'fill' ? b.w * 2 : w * k, tall = cs.objectFit === 'fill' ? b.h * 2 : h * k
    canvas.getContext('2d').drawImage(e, (canvas.width - wide) / 2, (canvas.height - tall) / 2, wide, tall)
    out.push(shape(b, corners(cs, b.w, b.h), fillWith(canvas)))
  }

  /* ---------- Antes de empezar ---------- */

  /* Los adornos que pone la hoja de estilos no están en la página: se convierten en piezas de verdad */
  const still = document.createElement('style')
  still.textContent = '*,*::before,*::after{transition:none!important}*:not(.cmd,.scroll),*::before,*::after{animation:none!important}'
  document.head.append(still)
  const made = []
  for (const e of [root, ...root.querySelectorAll('*')]) {
    if (e.ownerSVGElement || !e.checkVisibility()) continue
    for (const pseudo of ['::before', '::after']) {
      const cs = style(e, pseudo)
      if (cs.content === 'none' || cs.content === 'normal' || cs.display === 'none') continue
      const piece = document.createElement('i')
      piece.dataset.pseudo = pseudo
      piece.style.cssText = [...cs].map(p => `${p}:${cs.getPropertyValue(p)}!important`).join(';')
      piece.textContent = cs.content.replace(/^"|"$/g, '')
      made.push([e, pseudo, piece])
    }
  }
  for (const [e, pseudo, piece] of made) e[pseudo === '::before' ? 'prepend' : 'append'](piece)
  still.textContent += '*:not([data-pseudo])::before,*:not([data-pseudo])::after{content:none!important}'
  for (const e of root.querySelectorAll('textarea,input')) {
    const cs = style(e), copy = document.createElement('div'), hint = !e.value
    copy.style.cssText = [...cs].map(p => `${p}:${cs.getPropertyValue(p)}`).join(';') + `;white-space:${e.tagName === 'INPUT' ? 'pre' : 'pre-wrap'};overflow:hidden`
    copy.textContent = e.value || e.placeholder
    if (hint) copy.style.color = style(e, '::placeholder').color
    e.replaceWith(copy)
  }

  /* ---------- De delante a atrás ---------- */

  const TURNS = ['transform', 'rotate', 'scale', 'translate']
  const level = e => { const cs = style(e), z = parseInt(cs.zIndex); return Number.isNaN(z) || cs.position === 'static' && !/flex|grid/.test(style(e.parentElement).display) ? 0 : z }
  const alone = (e, cs) => cs.position !== 'static' && cs.zIndex !== 'auto' || +cs.opacity < 1 || cs.isolation === 'isolate' || cs.filter !== 'none' || TURNS.some(k => cs[k] !== 'none') || cs.maskImage !== 'none'
  const lifted = new Set()
  /* Los que se salen de su sitio por delante o por detrás, y que se pintan con los de este nivel */
  function lift(e, found) {
    for (const c of e.children) {
      if (c.ownerSVGElement) continue
      const z = level(c)
      if (z) { found.push([z, c]); lifted.add(c) } else if (!alone(c, style(c))) lift(c, found)
    }
    return found
  }
  async function inside(e, clip, out) {
    const list = []
    for (const c of e.childNodes) {
      if (c.nodeType === 3) list.push([0, c])
      else if (c.nodeType === 1 && !lifted.has(c)) {
        const z = level(c)
        list.push([z, c])
        if (!z && !alone(c, style(c))) list.push(...lift(c, []))
      }
    }
    for (const [, c] of list.map((x, i) => [x, i]).sort(([a, i], [b, j]) => a[0] - b[0] || i - j).map(([x]) => x)) {
      if (c.nodeType === 3) text(c, clip, out)
      else await element(c, clip, out)
    }
  }
  async function element(e, clip, out) {
    const cs = style(e)
    if (cs.display === 'none' || +cs.opacity < .01 || e.matches('.phrase [data-pseudo], .light')) return
    if (cs.visibility === 'hidden') return
    // Girado o estirado: se mide derecho y se le pone el giro al grupo
    let turn = ''
    if (TURNS.some(k => cs[k] !== 'none') && !e.matches('.num span')) {
      const parts = { transform: cs.transform, rotate: cs.rotate, scale: cs.scale, translate: cs.translate }
      const m = new DOMMatrix(cs.transform === 'none' ? '' : cs.transform), around = parts.rotate === 'none' ? new DOMMatrix() : new DOMMatrix(`rotate(${parts.rotate})`), size = parts.scale === 'none' ? new DOMMatrix() : new DOMMatrix(`scale(${parts.scale.replace(' ', ',')})`)
      const q = around.multiply(size).multiply(m), leaf = !e.children.length && !e.textContent.trim() && e.tagName !== 'svg'
      if (Math.abs(q.a - 1) + Math.abs(q.d - 1) + Math.abs(q.b) + Math.abs(q.c) > 1e-4 && !(leaf && Math.abs(q.b) + Math.abs(q.c) < 1e-4)) {
        const [ox, oy] = cs.transformOrigin.split(' ').map(parseFloat)
        for (const k of ['transform', 'rotate', 'scale']) e.style.setProperty(k, 'none', 'important')
        const r = e.getBoundingClientRect(), at = new DOMMatrix().translate(r.left - area.x + ox, r.top - area.y + oy).multiply(q).translate(-(r.left - area.x + ox), -(r.top - area.y + oy))
        turn = ` transform="matrix(${[at.a, at.b, at.c, at.d, at.e, at.f].map(v => +v.toFixed(4)).join(' ')})"`
      }
    }
    const rect = e.getBoundingClientRect(), free = cs.overflowX === 'visible' && cs.overflowY === 'visible'
    // Fuera de lo que se ve, como el relleno de una opción sin elegir. Lo que tiene dentro aún puede asomar
    const gone = !turn && (rect.right < clip.left + .5 || rect.left > clip.right - .5 || rect.bottom < clip.top + .5 || rect.top > clip.bottom - .5)
    if (gone && (!free || !e.children.length)) return
    const mine = []
    if (e.classList.contains('glyph')) await glyph(e, cs, mine)
    else if (e.tagName === 'svg') drawing(e, mine)
    else if (e.tagName === 'IMG' || e.tagName === 'CANVAS') { if (color(cs.backgroundColor)[1] || cs.boxShadow !== 'none') await boxOf(e, cs, mine); await picture(e, cs, mine); border(box(rect), corners(cs, rect.width, rect.height), cs, mine) }
    else if (e.classList.contains('num')) {
      // Las cifras que ruedan son diez, una encima de otra: aquí solo la que se ve
      if (e.dataset.value) {
        if (color(cs.backgroundColor)[1] > .004) await boxOf(e, cs, mine)
        const digit = e.querySelector('span') ?? e, r = e.getBoundingClientRect(), s = style(digit)
        ruler.font = fontOf(s)
        const { fontBoundingBoxAscent: up, fontBoundingBoxDescent: down } = ruler.measureText('0')
        write(e.dataset.value, digit.getBoundingClientRect().left - area.x, r.top - area.y + parseFloat(cs.paddingTop) + (parseFloat(s.fontSize) * 1.2 - up - down) / 2 + up, s, mine)
      }
    } else if (e.classList.contains('paper')) {
      const { art, edge, whole, r } = paper(e, mine)
      if (art && style(art).backgroundImage !== 'none') mine.push(shape(box(art.getBoundingClientRect()), corners(style(art), art.offsetWidth, art.offsetHeight), await photograph(style(art), box(art.getBoundingClientRect()))))
      const line = edge && style(edge), wide = line && parseFloat(line.borderLeftWidth)
      if (line && +line.opacity > .01 && wide && color(line.borderLeftColor)[1] > .004) mine.push(shape(grow(whole, -wide / 2), r.map(v => v - wide / 2), `id="Borde" fill="none" ${paint('stroke', line.borderLeftColor)} stroke-width="${n(wide)}"${+line.opacity < 1 ? ` opacity="${line.opacity}"` : ''}`))
    } else {
      if (!gone) await boxOf(e, cs, mine, dropped(cs))
      const within = free ? clip : { left: Math.max(clip.left, rect.left), top: Math.max(clip.top, rect.top), right: Math.min(clip.right, rect.right), bottom: Math.min(clip.bottom, rect.bottom) }
      const content = []
      await inside(e, within, content)
      // Solo se recorta lo que de verdad se sale, o se ve por las esquinas: menos máscaras en Figma
      const round = corners(cs, rect.width, rect.height), over = !free && content.length && (spills(e, rect) || round.some(v => v > 1) && fills(e, rect))
      if (over) { const key = id('recorte'); defs.push(`<clipPath id="${key}">${shape(box(rect), round, 'fill="white"')}</clipPath>`); mine.push(`<g clip-path="url(#${key})">${content.join('')}</g>`) } else mine.push(...content)
    }
    if (!mine.length) return
    const veil = e.dataset.pseudo || cs.maskImage === 'none' ? '' : fade(e, cs, box(rect)), name = e.dataset.pseudo ? '' : nameOf(e), dim = +cs.opacity < .999 ? ` opacity="${+(+cs.opacity).toFixed(3)}"` : ''
    if (name || dim || turn || veil) out.push(`<g${name ? ` id="${esc(name)}"` : ''}${dim}${turn}${veil}>${mine.join('')}</g>`)
    else out.push(...mine)
  }
  const painted = (e, cs) => /^(IMG|CANVAS)$/.test(e.tagName) || color(cs.backgroundColor)[1] > .004 || cs.backgroundImage !== 'none'
  /* ¿Hay algo pintado que asome fuera? El texto con puntos suspensivos ya se ha cortado él solo */
  function spills(e, r) {
    for (const c of e.querySelectorAll('*')) {
      if (c.ownerSVGElement || c.closest('.num') && c.tagName === 'SPAN' || !c.checkVisibility()) continue
      const cs = style(c), q = c.getBoundingClientRect()
      const words = [...c.childNodes].some(x => x.nodeType === 3 && x.data.trim()) && cs.textOverflow !== 'ellipsis' && cs.webkitLineClamp === 'none'
      if (!painted(c, cs) && !words) continue
      if (q.bottom <= r.top || q.top >= r.bottom || q.right <= r.left || q.left >= r.right) continue
      if (q.bottom > r.bottom + 1 || q.top < r.top - 1 || q.right > r.right + 1 || q.left < r.left - 1) return true
    }
    return false
  }
  const fills = (e, r) => [...e.querySelectorAll('*')].some(c => { if (c.ownerSVGElement || !c.checkVisibility()) return false; const cs = style(c), q = c.getBoundingClientRect(); return painted(c, cs) && q.width && (Math.abs(q.left - r.left) < 1 || Math.abs(q.right - r.right) < 1) && (Math.abs(q.top - r.top) < 1 || Math.abs(q.bottom - r.bottom) < 1) && !corners(cs, q.width, q.height).some(v => v > 1) })
  /* Lo que se apaga hacia un lado: el título de una pestaña, o un texto con más por leer */
  function fade(e, cs, b) {
    const m = cs.maskImage.match(/^linear-gradient\((.*)\)$/s)
    if (!m || split(cs.maskImage).length > 1) return ''
    const parts = split(m[1].replace(/var\(--below\)/g, cs.getPropertyValue('--below') || '0px')), across = /^90deg/.test(parts[0])
    if (across) parts.shift()
    const long = across ? b.w : b.h, stops = stopsOf(parts, long), from = stops[0].at * long
    if (stops.at(-1).at * long - from < 1) return ''
    // Un título que no llega a la parte apagada no necesita máscara
    if (across) { const range = document.createRange(); range.selectNodeContents(e); if (range.getBoundingClientRect().right - area.x <= b.x + from + 1) return '' } else if (e.scrollHeight <= e.clientHeight + 1 && e.scrollHeight < from + 1) return ''
    const key = id('apagado'), tint = gradient(cs.maskImage.replace(/var\(--below\)/g, cs.getPropertyValue('--below') || '0px'), b)
    defs.push(`<mask id="${key}" style="mask-type:alpha" maskUnits="userSpaceOnUse" x="${n(b.x)}" y="${n(b.y)}" width="${n(b.w)}" height="${n(b.h)}"><rect x="${n(b.x)}" y="${n(b.y)}" width="${n(b.w)}" height="${n(b.h)}" fill="url(#${tint})"/></mask>`)
    return ` mask="url(#${key})"`
  }

  const out = []
  await element(root, { left: area.x, top: area.y, right: area.x + area.width, bottom: area.y + area.height }, out)
  // Lo justo para que se le pueda pedir otra pose a la misma cara
  still.remove()
  for (const [, , piece] of made) piece.remove()
  return { body: out.join('\n'), defs: defs.join('\n') }
}
