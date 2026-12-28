// Monta la web de Steerbar: la portada y la documentación. Los textos de la documentación no se
// escriben aquí: salen de LEEME.md, plugins/LEEME.md y plugins/APARIENCIAS.md, y cada apartado va a su
// página. Si en una guía aparece uno nuevo o cambia de nombre, esto se para y dice cuál.
//
//   node web/montar.mjs            la deja en web/listo: se abre con doble clic y se publica tal cual
//   node web/montar.mjs --enlaces  además, mira si contestan los enlaces de fuera. Antes de publicarla
//   node web/montar.mjs --en=…     la deja en otra carpeta, que tiene que estar vacía
//   node web/fotos.mjs             hace otra vez las fotos de la tarjeta, si ha cambiado cómo se ve
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const AQUI = path.dirname(fileURLToPath(import.meta.url)), RAIZ = path.resolve(AQUI, '..'), OTRA = process.argv.find(x => x.startsWith('--en='))?.slice(5), LISTO = OTRA ? path.resolve(OTRA) : path.join(AQUI, 'listo')
// Dónde está publicada. Cuando el dominio funcione, https://steer.bar/: entonces sale también su CNAME
const SITIO = 'https://steer.bar/'
// El repositorio con el código, cuando sea público, y dónde invitar a un café. Vacíos, no se enlazan
const CODIGO = 'https://github.com/steerbar/steerbar', CAFE = 'https://ko-fi.com/steerbar'
const LEMA = 'Una barra flotante para Windows 11 que enseña en directo lo que hacen Claude y ChatGPT, y desde la que les contestas sin salir de lo que estés haciendo.'
// La dirección del instalador. Mientras esté vacía, la web dice que aún no se puede descargar
const DESCARGA = CODIGO + '/releases/latest/download/Steerbar-instalador.exe'
const VERSION = fs.readFileSync(path.join(RAIZ, 'app/Cargo.toml'), 'utf8').match(/^version = "(.+)"/m)[1]
const lee = archivo => fs.readFileSync(path.join(RAIZ, archivo), 'utf8').replace(/\r/g, '')
const para = motivo => { console.error('No se ha montado: ' + motivo); process.exit(1) }

/* ---------- Qué página lleva qué ---------- */

/* `de` son los apartados de las guías: [archivo, apartado, cómo se titula aquí]. Sin título, el texto
   va suelto debajo del de la página. `trocear` hace un apartado de cada punto de la lista. */
const L = 'LEEME.md', P = 'plugins/LEEME.md', A = 'plugins/APARIENCIAS.md'
const GRUPOS = [
  ['', [
    { slug: 'index', titulo: 'Inicio', icono: 'casa' },
  ]],
  ['Empezar', [
    { slug: 'instalar', titulo: 'Ponerlo en marcha', icono: 'bajar', foto: ['bienvenida'], lead: 'Un instalador y cuatro pasos. Sin cuentas ni claves.', de: [[L, 'Ponerlo en marcha', ''], [L, 'Quitarlo']] },
  ]],
  ['Usarlo', [
    { slug: 'mirar', titulo: 'Mirar', icono: 'ojo', foto: ['trabaja', 'pestanas'], lead: 'Qué hace el agente, cuánto lleva y qué le queda. De reojo, sin cambiar de ventana.', de: [[L, 'Mirar', '']], trocear: true },
    { slug: 'contestar', titulo: 'Contestar', icono: 'escudo', foto: ['permiso', 'pregunta'], lead: 'El comando entero delante y dos botones. Nada se aprueba porque pase el tiempo.', de: [[L, 'Contestar', '']], trocear: true },
    { slug: 'escribir', titulo: 'Escribir y dictar', icono: 'mic', foto: ['dictar'], lead: 'Con el teclado o con la voz, sin salir de lo que estés haciendo.', de: [[L, 'Escribir', '']], trocear: true },
    { slug: 'colocar', titulo: 'Colocarla a tu gusto', icono: 'mover', foto: ['opciones', 'clara'], lead: 'Dónde está, qué tamaño tiene y cuándo se recoge.', de: [[L, 'Colocarla a tu gusto', '']], trocear: true },
  ]],
  ['Con qué funciona', [
    { slug: 'chatgpt', titulo: 'ChatGPT y Codex', icono: 'chatgpt', foto: ['chatgpt'], lead: 'Lo que se ve y lo que se contesta desde la tarjeta, en el chat normal y en Codex.', de: [[L, 'Con ChatGPT', '']] },
    { slug: 'nube', titulo: 'La nube de Claude', icono: 'nube', lead: 'Los proyectos y las sesiones que no corren en tu ordenador.', de: [[L, 'Con los proyectos y las sesiones en la nube de Claude', '']] },
    { slug: 'limites', titulo: 'Límites conocidos', icono: 'aviso', lead: 'Lo que todavía no hace, y con qué hay que tener cuidado.', de: [[L, 'Límites conocidos', '']] },
  ]],
  ['Plugins', [
    { slug: 'plugins', titulo: 'Plugins y apariencias', icono: 'plugin', foto: ['plugins', 'encender'], lead: 'Dentro va lo justo. Lo demás se añade, y puede hacerlo cualquiera.', de: [[L, 'Plugins y apariencias', '']] },
    { slug: 'hacer-un-plugin', titulo: 'Hacer un plugin', icono: 'codigo', lead: 'Una carpeta con una ficha. El primero funciona en dos minutos.', de: [[P, 'Plugins de Steerbar', ''], [P, 'El primero, en dos minutos'], [P, 'steerbar.json'], [P, 'Qué hay en esta carpeta', 'Qué hay en la carpeta plugins']], encargo: true },
    { slug: 'agente', titulo: 'Un agente', icono: 'agente', foto: ['hermes'], lead: 'Que el tuyo tenga su icono en la barra, con su plan, sus mensajes y sus permisos.', de: [[P, 'Un agente', '']] },
    { slug: 'escuchar', titulo: 'Algo que escucha', icono: 'ondas', lead: 'Entérate de lo que hacen los demás: apúntalo, avisa en otro sitio o enciende una luz.', de: [[P, 'Algo que escucha', '']] },
    { slug: 'compartir', titulo: 'Antes de compartirlo', icono: 'visto', lead: 'Lo que hay que mirar para que no moleste a nadie.', de: [[P, 'Para que se porte bien'], [P, 'Cuando algo no va'], [P, 'Seguridad']] },
    { slug: 'protocolo', titulo: 'Sin las piezas', icono: 'flechas', lead: 'Qué se dicen Steerbar y tu programa, para hacerlo en cualquier lenguaje.', de: [[P, 'Sin las piezas: qué se dicen', '']] },
    { slug: 'apariencias', titulo: 'Hacer una apariencia', icono: 'skin', foto: ['papel', 'estilos'], lead: 'Colores, letra, tamaños y fondos. Es una lista de valores, no código.', de: [[A, 'Apariencias de Steerbar', ''], [A, 'La primera, en un minuto'], [A, 'Cada agente, con la suya'], [A, 'Los valores'], [A, 'Que se lea siempre'], [A, 'Trucos']] },
  ]],
  ['Por dentro', [
    { slug: 'como-funciona', titulo: 'Cómo funciona', icono: 'candado', lead: 'De dónde sale lo que ves, qué se guarda y quién puede aprobar.', de: [[L, 'Cómo funciona', '']] },
    { slug: 'codigo', titulo: 'El código', icono: 'consola', lead: 'Cómo está repartido, cómo se compila y qué piezas son de otros.', de: [[L, 'Para quien toque el código', ''], [P, 'Los que vienen con Steerbar', 'Los plugins que vienen con Steerbar'], [L, 'De otros', 'Piezas de otros'], [L, 'Licencia']] },
  ]],
]
const PAGINAS = GRUPOS.flatMap(([grupo, suyas]) => suyas.map(p => ({ ...p, grupo })))
/* Adónde lleva en la web lo que en las guías es un archivo */
const DESTINOS = { 'plugins/LEEME.md': 'hacer-un-plugin', 'LEEME.md': 'hacer-un-plugin', 'plugins/APARIENCIAS.md': 'apariencias', 'APARIENCIAS.md': 'apariencias' }
/* Con qué otras palabras se busca cada cosa: las que no salen en su texto */
const CLAVES = {
  'Ponerlo en marcha': 'instalar descargar bajar empezar', 'Quitarlo': 'desinstalar borrar eliminar', 'Límites conocidos': 'problemas errores fallos mac linux', 'Escribir y dictar': 'mensaje micrófono hablar',
  'Colocarla a tu gusto': 'mover tamaño ajustes', 'Hacer una apariencia': 'skin tema colores css', 'Plugins y apariencias': 'extensiones addons skins', 'Cómo funciona': 'privacidad seguridad datos', 'Hacer un plugin': 'extensión addon api sdk',
  'Antes de compartirlo': 'publicar errores', 'Sin las piezas': 'protocolo json stdin stdout',
}
/* Lo que necesita un plugin para hablar con Steerbar: se baja de la propia web */
const PIEZAS_DEL_KIT = ['kit/steerbar.mjs', 'kit/steerbar.py']
const titulada = slug => PAGINAS.find(p => p.slug === slug).titulo

const FOTOS = {
  bienvenida: 'La primera vez: cuatro pasos, y se pueden saltar', clara: 'La misma tarjeta, en claro', trabaja: 'Qué hace ahora, cuánto lleva y el plan', pestanas: 'Una pestaña por conversación', permiso: 'El comando se ve entero antes de contestar',
  pregunta: 'Una pregunta, con sus opciones', dictar: 'Lo que dices va saliendo mientras hablas', opciones: 'Las opciones, con clic derecho en la cara', chatgpt: 'Codex, con su color', plugins: 'Los plugins que hay, y cuáles están encendidos',
  encender: 'Antes de encender uno se ve qué va a poder hacer', hermes: 'Hermes, que llega con un plugin', papel: 'Papel claro, una apariencia de ejemplo', estilos: 'Un estilo para cada agente',
}

/* ---------- Los apartados de una guía ---------- */

const guias = {}
for (const archivo of [L, P, A]) {
  let valla = false
  guias[archivo] = []
  for (const linea of lee(archivo).split('\n')) {
    if (/^\s*```/.test(linea)) valla = !valla
    const h = !valla && linea.match(/^(#{1,4}) (.+)/)
    if (h) guias[archivo].push({ nivel: h[1].length, titulo: h[2], texto: '', usado: false })
    else guias[archivo].at(-1).texto += linea + '\n'
  }
}
const pelado = s => s.replace(/`/g, '')

/* El Markdown de una página. Sus títulos empiezan siempre en el segundo nivel */
function cuerpo({ slug, de, trocear }) {
  const trozos = de.map(([archivo, titulo, como]) => {
    const guia = guias[archivo], i = guia.findIndex(x => pelado(x.titulo) === titulo)
    if (i < 0) para(`${archivo} ya no tiene el apartado «${titulo}», que va en ${slug}.html`)
    const uno = guia[i], resto = guia.slice(i + 1), hasta = resto.findIndex(x => x.nivel <= uno.nivel)
    // La cabecera de una guía es solo lo que va antes de su primer apartado
    const dentro = uno.nivel === 1 ? [] : hasta < 0 ? resto : resto.slice(0, hasta)
    for (const x of [uno, ...dentro]) x.usado = true
    const suelto = como === '', baja = uno.nivel - (suelto ? 1 : 2)
    return (suelto ? '' : `## ${como ?? uno.titulo}\n`) + uno.texto + dentro.map(x => '#'.repeat(x.nivel - baja) + ' ' + x.titulo + '\n' + x.texto).join('')
  })
  const md = trozos.join('\n')
  // «- **Las pestañas** son…» pasa a ser un apartado: así cada cosa sale en el índice y en el buscador
  return trocear ? md.replace(/^- \*\*(.+?)[:.]?\*\*[,:]?\s*(.)(.*)$((?:\n {2}.*)*)/gm, (_, titulo, a, b, lista) => `## ${titulo}\n\n${a.toUpperCase()}${b}\n${lista.replace(/^ {2}/gm, '')}\n`) : md
}

/* ---------- De Markdown a HTML: lo que usan las guías ---------- */

const esc = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;')
const slugDe = s => pelado(s).normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase().replace(/[^a-z0-9]+/g, '-').replace(/^-|-$/g, '')

const fuera = (destino, texto) => destino ? `<a class="fuera" href="${destino}" rel="noopener">${texto}</a>` : ''
function enlace(texto, destino) {
  if (/^https?:/.test(destino)) return fuera(destino, texto)
  const [archivo, ancla] = destino.split('#'), slug = DESTINOS[archivo]
  if (slug) return `<a href="${slug}.html${ancla ? '#' + ancla : ''}">${/\.md$/.test(texto) ? titulada(slug) : texto}</a>`
  // Lo demás son archivos del repositorio, y las guías que los citan están en plugins/
  if (PIEZAS_DEL_KIT.includes(archivo)) return `<a href="${archivo}" download>${texto}</a>`
  if (!fs.existsSync(path.join(RAIZ, 'plugins', archivo))) para(`un enlace lleva a «${destino}», que no existe`)
  return fuera(CODIGO && `${CODIGO}/tree/main/plugins/${archivo}`, texto) || texto
}

function linea(s) {
  const codigo = []
  s = s.replace(/`([^`]+)`/g, (_, c) => `\u0001${codigo.push(esc(c)) - 1}\u0002`)
  s = esc(s).replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>')
  const pon = (t, como) => t.replace(/\u0001(\d+)\u0002/g, (_, i) => como(`<code>${codigo[i]}</code>`, codigo[i]))
  s = s.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (_, texto, destino) => enlace(pon(texto, c => c), destino))
  // Lo que las guías citan de su carpeta, aquí lleva a ella: quien lee la web no la tiene delante
  return pon(s, (c, nombre) => /^(?:kit|(?:kit|ejemplos)\/[\w./-]+)$/.test(nombre) && fs.existsSync(path.join(RAIZ, 'plugins', nombre)) ? enlace(c, nombre) : c)
}

/* Colores para el código: comentarios, textos, números y palabras de cada lenguaje */
const PALABRAS = {
  js: 'import|from|export|const|let|await|async|return|if|else|for|of|new|throw|function|true|false|null',
  python: 'from|import|def|return|if|else|for|in|not|class|with|as|True|False|None',
  rust: 'use|let|mut|fn|pub|struct|enum|impl|match|if|else|for|in|return|true|false', json: 'true|false|null',
}
function colorea(codigo, lengua) {
  if (!PALABRAS[lengua]) return esc(codigo)
  const partes = new RegExp([`(${lengua === 'python' ? '#[^\\n]*' : '\\/\\/[^\\n]*'})`, `("(?:\\\\.|[^"\\\\\\n])*"|'(?:\\\\.|[^'\\\\\\n])*'|\`(?:\\\\.|[^\`\\\\])*\`)(\\s*:)?`, `\\b(${PALABRAS[lengua]})\\b`, '\\b(\\d+(?:\\.\\d+)?)\\b', '([A-Za-z_]\\w*)(?=!?\\()'].join('|'), 'g')
  let fin = 0, html = ''
  for (const m of codigo.matchAll(partes)) {
    const [todo, nota, texto, dos, palabra, numero, llama] = m
    const pinta = (clase, t) => `<i class="${clase}">${esc(t)}</i>`
    html += esc(codigo.slice(fin, m.index))
    html += nota ? pinta('n', nota) : texto ? pinta(dos && lengua === 'json' ? 'l' : 't', texto) + (dos ?? '') : palabra ? pinta('p', palabra) : numero ? pinta('c', numero) : pinta('l', llama)
    fin = m.index + todo.length
  }
  return html + esc(codigo.slice(fin))
}
const NOMBRES = { js: 'JavaScript', json: 'JSON', python: 'Python', rust: 'Rust', powershell: 'PowerShell' }
const bloqueDeCodigo = (codigo, lengua, titulo = NOMBRES[lengua] ?? '') => `<div class="codigo"><div class="barra"><span>${titulo}</span><button type="button" class="copia">Copiar</button></div><pre tabindex="0"><code>${colorea(codigo, lengua)}</code></pre></div>`

/* Una lista, con las que lleve dentro */
function lista(lineas) {
  const sangria = lineas[0].match(/^ */)[0].length, ordenada = /^\s*\d/.test(lineas[0]), puntos = []
  for (const l of lineas) {
    if (l.match(/^ */)[0].length === sangria) puntos.push([l.replace(/^\s*(?:[-*]|\d+\.) /, ''), []])
    else puntos.at(-1)[1].push(l)
  }
  const t = ordenada ? 'ol' : 'ul'
  return `<${t}>${puntos.map(([texto, dentro]) => `<li>${linea(texto)}${dentro.length ? lista(dentro) : ''}</li>`).join('')}</${t}>`
}
/* Los topes de una celda son las barras que no van dentro de un `código` */
const celdas = l => l.trim().replace(/`[^`]*`/g, c => c.replace(/\|/g, '\u0003')).replace(/^\||\|$/g, '').split('|').map(c => linea(c.trim().replace(/\u0003/g, '|')))

function html(md) {
  const l = md.split('\n'), sale = [], indice = [], anclas = new Set()
  const hasta = (i, sigue) => { let j = i; while (j < l.length && sigue(l[j])) j++; return j }
  for (let i = 0; i < l.length;) {
    if (!l[i].trim()) { i++; continue }
    const valla = l[i].match(/^```(\w*)/), titulo = l[i].match(/^(#{2,4}) (.+)/)
    if (valla) {
      const j = hasta(i + 1, x => !/^```/.test(x))
      sale.push(bloqueDeCodigo(l.slice(i + 1, j).join('\n'), valla[1]))
      i = j + 1
    } else if (titulo) {
      let ancla = slugDe(titulo[2])
      for (let n = 2; anclas.has(ancla); n++) ancla = slugDe(titulo[2]) + '-' + n
      anclas.add(ancla)
      const nivel = titulo[1].length
      indice.push({ nivel, titulo: pelado(titulo[2]), ancla })
      sale.push(`<h${nivel} id="${ancla}"><a class="ancla" href="#${ancla}" aria-hidden="true" tabindex="-1">#</a>${linea(titulo[2])}</h${nivel}>`)
      i++
    } else if (l[i].startsWith('|')) {
      const j = hasta(i, x => x.startsWith('|')), [cabeza, , ...filas] = l.slice(i, j).map(celdas)
      sale.push(`<div class="tabla" tabindex="0"><table class="c${cabeza.length}"><thead><tr>${cabeza.map(c => `<th scope="col">${c}</th>`).join('')}</tr></thead><tbody>${filas.map(f => `<tr>${f.map(c => `<td>${c}</td>`).join('')}</tr>`).join('')}</tbody></table></div>`)
      i = j
    } else if (l[i].startsWith('>')) {
      const j = hasta(i, x => x.startsWith('>'))
      sale.push(`<aside class="nota">${icono('aviso')}<p>${linea(l.slice(i, j).map(x => x.replace(/^> ?/, '')).join(' '))}</p></aside>`)
      i = j
    } else if (/^\s*(?:[-*]|\d+\.) /.test(l[i])) {
      const j = hasta(i, x => /^\s*(?:[-*]|\d+\.) /.test(x))
      sale.push(lista(l.slice(i, j)))
      i = j
    } else {
      const j = hasta(i, x => x.trim() && !/^(?:```|#{2,4} |\||>|\s*(?:[-*]|\d+\.) )/.test(x))
      sale.push(`<p>${linea(l.slice(i, j).join(' '))}</p>`)
      i = j
    }
  }
  return { html: sale.join('\n'), indice }
}

/* ---------- Los dibujos ---------- */

/* Los iconos de la tarjeta, y los que faltan, con el mismo trazo */
const ICONOS = Object.fromEntries([...lee('interfaz/index.html').matchAll(/<symbol id="i-(\w+)" viewBox="0 0 24 24">(.+?)<\/symbol>/g)].map(m => [m[1], m[2]]))
Object.assign(ICONOS, {
  casa: '<path d="M4 11.2 12 4l8 7.2V19a1 1 0 0 1-1 1h-4.5v-5.5h-5V20H5a1 1 0 0 1-1-1Z"/>', bajar: '<path d="M12 4v11M7.2 10.5 12 15.3l4.8-4.8M5 20h14"/>',
  ojo: '<path d="M2.5 12S6 5.7 12 5.7 21.5 12 21.5 12 18 18.3 12 18.3 2.5 12 2.5 12Z"/><circle cx="12" cy="12" r="2.7"/>', escudo: '<path d="M12 2.8 20 6v5c0 5-3.1 8.3-8 10.4C7.1 19.3 4 16 4 11V6Z"/><path d="m8.7 11.8 2.4 2.4 4.3-4.8"/>',
  mover: '<path d="M12 3v18M3 12h18M9.2 5.8 12 3l2.8 2.8M9.2 18.2 12 21l2.8-2.8M5.8 9.2 3 12l2.8 2.8M18.2 9.2 21 12l-2.8 2.8"/>', nube: '<path d="M7 18.5a4.5 4.5 0 0 1-.6-8.96A6 6 0 0 1 18 8.7a4.95 4.95 0 0 1-.6 9.8Z"/>',
  aviso: '<circle cx="12" cy="12" r="9"/><path d="M12 7.5v5.5M12 16.3v.1"/>', codigo: '<path d="M8.3 7.5 3.8 12l4.5 4.5M15.7 7.5l4.5 4.5-4.5 4.5M13.7 5l-3.4 14"/>', agente: '<rect x="4" y="7" width="16" height="12" rx="3.5"/><path d="M12 3.5V7M9 12v2M15 12v2"/>',
  ondas: '<path d="M4 10v4M8 7v10M12 4v16M16 8v8M20 10.5v3"/>', visto: '<path d="M5 12.5l4.6 4.6L19.5 7"/>', flechas: '<path d="M4 8.5h15l-3.5-3.5M20 15.5H5L8.5 19"/>', candado: '<rect x="5" y="10.5" width="14" height="9.5" rx="2.5"/><path d="M8.3 10.5V8a3.7 3.7 0 0 1 7.4 0v2.5"/>',
  consola: '<rect x="3" y="4.5" width="18" height="15" rx="3"/><path d="m7.5 9.5 2.7 2.5-2.7 2.5M12.5 14.8h4"/>', lupa: '<circle cx="11" cy="11" r="6.5"/><path d="m16 16 4.5 4.5"/>', menu: '<path d="M4 7h16M4 12h16M4 17h16"/>', sigue: '<path d="M9.5 6l6 6-6 6"/>', copia: '<rect x="8.5" y="8.5" width="11.5" height="11.5" rx="2.5"/><path d="M15.5 8.5V6A2 2 0 0 0 13.5 4H6a2 2 0 0 0-2 2v7.5a2 2 0 0 0 2 2h2.5"/>',
  sol: '<circle cx="12" cy="12" r="4"/><path d="M12 2.5v2.2M12 19.3v2.2M2.5 12h2.2M19.3 12h2.2M5.3 5.3l1.5 1.5M17.2 17.2l1.5 1.5M18.7 5.3l-1.5 1.5M6.8 17.2l-1.5 1.5"/>', luna: '<path d="M20 14.3A8.3 8.3 0 0 1 9.7 4a8.3 8.3 0 1 0 10.3 10.3Z"/>', pantalla: '<rect x="3" y="4.5" width="18" height="12" rx="2.5"/><path d="M9 20h6"/>',
  indice: '<path d="M4 6.5h10M4 12h16M4 17.5h7"/>', github: '<path d="M9 19c-4 1.3-4-2.2-6-2.7M15 21.5v-3.6c0-1 .1-1.5-.5-2.1 2.8-.3 5.5-1.4 5.5-6a4.7 4.7 0 0 0-1.3-3.2c.2-.6.5-1.7-.1-3.3 0 0-1-.3-3.4 1.3a11.7 11.7 0 0 0-6.2 0C6.6 3 5.6 3.3 5.6 3.3c-.6 1.6-.3 2.7-.1 3.3a4.7 4.7 0 0 0-1.3 3.2c0 4.6 2.7 5.7 5.5 6-.5.5-.6 1-.5 2v3.7"/>',
})
const icono = nombre => { if (!ICONOS[nombre]) para('no hay icono ' + nombre); return `<svg class="ico" viewBox="0 0 24 24" aria-hidden="true">${ICONOS[nombre]}</svg>` }
const CARA = '<svg class="cara" viewBox="0 0 24 24" aria-hidden="true"><rect x="1" y="1" width="22" height="22" rx="6"/><g transform="translate(2.4 6) scale(.192)"><rect x="4" y="10" width="34" height="17" rx="8.5"/><rect x="62" y="10" width="34" height="17" rx="8.5"/><rect x="46" y="34" width="34" height="17" rx="8.5"/></g></svg>'
/* Un paisaje dibujado, para que la tarjeta negra tenga algo detrás. Los colores los pone la clase */
const PAISAJE = '<svg class="paisaje" viewBox="0 0 64 40" preserveAspectRatio="xMidYMid slice" aria-hidden="true"><path fill="var(--cielo)" d="M-40-80H104V80H-40z"/><circle cx="48" cy="9" r="4.6" fill="var(--sol)"/><path fill="var(--lejos)" d="M-40 28Q14 13 33 26T104 21V120H-40z"/><path fill="var(--cerca)" d="M-40 34Q22 25 104 33V120H-40z"/></svg>'

const medidas = fs.existsSync(path.join(AQUI, 'imagenes/medidas.json')) ? JSON.parse(fs.readFileSync(path.join(AQUI, 'imagenes/medidas.json'), 'utf8')) : {}
function foto(nombre) {
  const [ancho, alto] = medidas[nombre] ?? para(`falta la foto «${nombre}»: node web/fotos.mjs`)
  return `<img src="imagenes/${nombre}.webp" width="${ancho}" height="${alto}" alt="${esc(FOTOS[nombre])}" loading="lazy" decoding="async">`
}
const lamina = (nombres, escena) => `<figure class="lamina e${escena % 4}">${PAISAJE}<div>${nombres.map(foto).join('')}</div><figcaption>${nombres.map(n => `<span>${esc(FOTOS[n])}.</span>`).join(' ')}</figcaption></figure>`

/* ---------- La página ---------- */

const MENU = GRUPOS.map(([grupo, suyas]) => (slug => `${grupo ? `<p>${grupo}</p>` : ''}<ul>${suyas.map(p => `<li><a href="${p.slug}.html"${p.slug === slug ? ' aria-current="page"' : ''}>${icono(p.icono)}${p.titulo}</a></li>`).join('')}</ul>`))
const ENCARGO = `Lee ${SITIO}llms-full.txt y hazme un plugin de Steerbar que [lo que quieras]. Déjalo en una carpeta con su steerbar.json, pruébalo y dime qué tengo que copiar y dónde.`
const encargo = `<div class="encargo">${icono('agente')}<div><strong>Pídeselo a tu agente</strong><p>${esc(ENCARGO)}</p></div><button type="button" class="copia" data-texto="${esc(ENCARGO)}">Copiar</button></div>`

function pagina(p, { dentro, indice, md, nombre }) {
  const n = PAGINAS.indexOf(p), portada = p.slug === 'index', titulo = nombre ?? (portada ? 'Steerbar · Menos ruido. Más control.' : `${p.titulo} · Steerbar`)
  const junto = (q, clase, que) => q ? `<a class="${clase}" href="${q.slug}.html"><span>${que}</span><strong>${q.titulo}</strong></a>` : '<span></span>'
  const resumen = portada ? LEMA : p.lead
  return `<!doctype html>
<html lang="es">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>${titulo}</title>
<meta name="description" content="${esc(resumen)}">
<link rel="canonical" href="${SITIO}${portada ? '' : p.slug + '.html'}">
<meta property="og:type" content="website"><meta property="og:site_name" content="Steerbar"><meta property="og:locale" content="es_ES">
<meta property="og:title" content="${esc(titulo)}"><meta property="og:description" content="${esc(resumen)}">
<meta property="og:url" content="${SITIO}${portada ? '' : p.slug + '.html'}"><meta property="og:image" content="${SITIO}social.png"><meta property="og:image:alt" content="La tarjeta de Steerbar pidiendo permiso, junto al lema Menos ruido. Más control.">
<meta name="twitter:card" content="summary_large_image">
<meta name="theme-color" content="#111111" media="(prefers-color-scheme:dark)"><meta name="theme-color" content="#fcfbf9" media="(prefers-color-scheme:light)">
<link rel="icon" href="favicon.svg" type="image/svg+xml">
<link rel="alternate" type="text/markdown" href="${p.slug}.md">
<script>try{document.documentElement.dataset.tema=localStorage.tema||''}catch{}</script>
<link rel="stylesheet" href="web.css">
</head>
<body class="${portada ? 'portada' : 'guia'}">
<a class="salto" href="#texto">Ir al texto</a>
<header class="arriba"><div>
  <button type="button" class="solo-movil" id="abre-menu" aria-label="Menú" aria-controls="menu" aria-expanded="false">${icono('menu')}</button>
  <a class="marca" href="index.html">${CARA}steerbar</a>
  <button type="button" class="busca" id="abre-buscador">${icono('lupa')}<span>Buscar…</span><kbd>Ctrl K</kbd></button>
  <nav aria-label="Enlaces"><a href="hacer-un-plugin.html">Plugins</a>${fuera(CODIGO, 'GitHub')}<a class="boton" href="instalar.html">Instalar</a></nav>
</div></header>
<div class="columnas">
<nav class="menu" id="menu" aria-label="Documentación">${MENU.map(f => f(p.slug)).join('')}</nav>
<main id="texto" tabindex="-1">
<article>
${portada ? '' : `<p class="grupo">${p.grupo}</p>
<div class="titulo"><h1>${p.titulo}</h1><button type="button" class="copia" id="copia-pagina" title="Copia el texto de esta página, para dárselo a tu agente">${icono('copia')}<span>Copiar para tu agente</span></button></div>
<p class="lead">${p.lead}</p>
${indice.length > 2 ? `<details class="indice-movil"><summary>${icono('indice')}En esta página</summary><ul>${indice.filter(x => x.nivel === 2).map(x => `<li><a href="#${x.ancla}">${esc(x.titulo)}</a></li>`).join('')}</ul></details>` : ''}`}
${dentro}
</article>
${portada ? '' : `<nav class="juntos" aria-label="Página anterior y siguiente">${junto(PAGINAS[n - 1], 'antes', 'Anterior')}${junto(PAGINAS[n + 1], 'despues', 'Siguiente')}</nav>`}
<footer><span>Steerbar ${VERSION} · Sin cookies ni rastreadores: esta web no carga nada de fuera.</span><span>${fuera(CODIGO, 'GitHub')} ${fuera(CAFE, 'Ko-fi')} <a href="llms.txt">llms.txt</a></span></footer>
</main>
<aside class="indice" aria-label="En esta página">${indice.length > 1 ? `<p>${icono('indice')}En esta página</p><ul>${indice.filter(x => x.nivel < 4).map(x => `<li class="n${x.nivel}"><a href="#${x.ancla}">${esc(x.titulo)}</a></li>`).join('')}</ul>` : ''}
<div class="tema" role="group" aria-label="Colores de la página"><button type="button" data-tema="claro" aria-label="Claro" title="Claro">${icono('sol')}</button><button type="button" data-tema="" aria-label="Como el sistema" title="Como el sistema">${icono('pantalla')}</button><button type="button" data-tema="oscuro" aria-label="Oscuro" title="Oscuro">${icono('luna')}</button></div></aside>
</div>
<dialog id="buscador" aria-label="Buscar en la documentación"><form method="dialog">${icono('lupa')}<input type="search" id="que" placeholder="Buscar en la documentación" autocomplete="off" spellcheck="false" aria-controls="hallado"><button aria-label="Cerrar">Esc</button></form><ul id="hallado"></ul></dialog>
${md ? `<script type="text/markdown" id="md">${md.replace(/<\/script/gi, '<\\/script')}</script>` : ''}
<script src="web.js" defer></script>
</body>
</html>
`
}

/* ---------- Montarla ---------- */

// Solo se vacía la nuestra. En cualquier otra carpeta no se borra nada: tiene que venir vacía
if (!OTRA) fs.rmSync(LISTO, { recursive: true, force: true })
else if (fs.existsSync(LISTO) && fs.readdirSync(LISTO).length) para(`en ${LISTO} ya hay cosas`)
fs.mkdirSync(LISTO, { recursive: true })
const escribe = (nombre, texto) => fs.writeFileSync(path.join(LISTO, nombre), texto)
const entero = md => md.replace(/\[([^\]]+)\]\(([^)\s]+)\)/g, (todo, texto, d) => {
  const [a, ancla] = d.split('#')
  return /^https?:/.test(d) ? todo : DESTINOS[a] ? `[${texto}](${SITIO}${DESTINOS[a]}.md${ancla ? '#' + ancla : ''})` : CODIGO ? `[${texto}](${CODIGO}/tree/main/plugins/${a})` : texto
})
const buscar = [], textos = []
const bajar = `<a class="boton" href="${DESCARGA}">${icono('bajar')}Descargar para Windows</a>`

PAGINAS.forEach((p, n) => {
  if (p.slug === 'index') return
  const md = cuerpo(p), { html: dentro, indice } = html(md)
  const limpio = `# ${p.titulo}\n\n${p.lead}\n\n${entero(md).replace(/\n{3,}/g, '\n\n').trim()}\n`
  escribe(p.slug + '.md', limpio)
  textos.push(limpio)
  const antes = p.encargo ? encargo : p.slug !== 'instalar' ? '' : DESCARGA ? `<p class="botones">${bajar}</p>` : `<aside class="nota">${icono('aviso')}<p>Todavía no se puede descargar. Así será cuando salga.</p></aside>`
  escribe(p.slug + '.html', pagina(p, { dentro: (antes ? antes + '\n' : '') + (p.foto ? lamina(p.foto, n) + '\n' : '') + dentro, indice, md: limpio }))
  // Para el buscador, un trozo por apartado, sin las marcas del Markdown
  const plano = t => t.replace(/^```.*$/gm, '').replace(/^\|[\s:|-]+\|$/gm, '').replace(/\[([^\]]+)\]\([^)]+\)/g, '$1').replace(/[*`]/g, '').replace(/[>|#]/g, ' ').replace(/\s+/g, ' ').trim()
  const trozos = md.split(/^#{2,4} .+$/m)
  buscar.push([p.slug, p.titulo, '', p.lead + ' ' + plano(trozos[0]), CLAVES[p.titulo] ?? ''], ...indice.map((x, i) => [p.slug + '.html#' + x.ancla, p.titulo, x.titulo, plano(trozos[i + 1]), CLAVES[x.titulo] ?? '']))
})
for (const [archivo, guia] of Object.entries(guias)) for (const x of guia) if (!x.usado && x.texto.trim() && !(archivo === L && x.nivel === 1)) para(`el apartado «${x.titulo}» de ${archivo} no está en ninguna página`)

{
  // La portada se escribe a mano. Lo que va entre llaves dobles lo pone esto
  const PIEZAS = {
    icono, foto, lamina: n => lamina(n.split('+'), 0), paisaje: () => PAISAJE, encargo: () => encargo,
    descarga: () => DESCARGA ? `${bajar}<a class="boton suave" href="instalar.html">Ponerlo en marcha</a>` : '<a class="boton" href="instalar.html">Ponerlo en marcha</a>',
    estado: () => DESCARGA ? `Windows 11 · versión ${VERSION}` : 'Windows 11 · muy pronto',
    codigo: archivo => { const t = lee('web/ejemplo/' + archivo).trim(); return bloqueDeCodigo(t, { mjs: 'js', py: 'python', json: 'json' }[archivo.split('.').at(-1)], archivo) },
    github: () => CODIGO ? `<a class="boton suave" href="${CODIGO}" rel="noopener">${icono('github')}GitHub</a>` : '',
  }
  const dentro = lee('web/portada.html').replace(/\{\{(\w+)(?: ([^}]+))?\}\}/g, (_, pieza, que) => PIEZAS[pieza](que))
  const indice = [...dentro.matchAll(/<h2 id="([^"]+)">(.+?)<\/h2>/g)].map(m => ({ nivel: 2, ancla: m[1], titulo: m[2] }))
  const p = PAGINAS[0]
  escribe('index.html', pagina(p, { dentro, indice }))
  const mapa = `# Steerbar\n\n> ${LEMA}\n\n` + GRUPOS.slice(1).map(([g, suyas]) => `## ${g}\n\n${suyas.map(q => `- [${q.titulo}](${SITIO}${q.slug}.md): ${q.lead}`).join('\n')}`).join('\n\n') + `\n\nTodo junto: ${SITIO}llms-full.txt\n`
  escribe('index.md', mapa)
  escribe('llms.txt', mapa)
  escribe('llms-full.txt', `# Steerbar\n\n${LEMA}\n\nLas piezas para hacer un plugin: ${PIEZAS_DEL_KIT.map(x => SITIO + x).join(' y ')}\n\n${textos.join('\n---\n\n')}`)
}
escribe('buscar.js', `window.BUSCAR = ${JSON.stringify(buscar)}\n`)
// Sale desde cualquier dirección, así que lo suyo se busca desde la raíz
escribe('404.html', pagina({ slug: 'index' }, { nombre: 'Aquí no hay nada · Steerbar', dentro: '<h1 class="lema">Aquí no hay nada.</h1><p class="lead">Puede que la página haya cambiado de nombre. Prueba a buscarla con <kbd>Ctrl K</kbd> o vuelve al <a href="index.html">inicio</a>.</p>', indice: [] }).replace('<head>', '<head>\n<base href="/">').replace('href="#texto"', 'href="404.html#texto"').replace('rel="canonical"', 'rel="home"'))
escribe('sitemap.xml', `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${PAGINAS.map(p => `<url><loc>${SITIO}${p.slug === 'index' ? '' : p.slug + '.html'}</loc></url>`).join('\n')}\n</urlset>\n`)
escribe('robots.txt', `User-agent: *\nAllow: /\nSitemap: ${SITIO}sitemap.xml\n`)
if (!SITIO.includes('.github.io')) escribe('CNAME', new URL(SITIO).host + '\n')
escribe('.nojekyll', '')
for (const archivo of ['web.css', 'web.js', 'favicon.svg']) fs.copyFileSync(path.join(AQUI, archivo), path.join(LISTO, archivo))
fs.mkdirSync(path.join(LISTO, 'kit'))
for (const archivo of PIEZAS_DEL_KIT) fs.copyFileSync(path.join(RAIZ, 'plugins', archivo), path.join(LISTO, archivo))
fs.cpSync(path.join(AQUI, 'imagenes'), path.join(LISTO, 'imagenes'), { recursive: true, filter: f => !/medidas\.json$|social\.png$/.test(f) })
if (fs.existsSync(path.join(AQUI, 'imagenes/social.png'))) fs.copyFileSync(path.join(AQUI, 'imagenes/social.png'), path.join(LISTO, 'social.png'))

/* La tarjeta de la portada: la interfaz de la app, tal cual, con su muestra y nuestro guion */
fs.cpSync(path.join(RAIZ, 'interfaz'), path.join(LISTO, 'muestra'), { recursive: true })
for (const archivo of ['muestra.css', 'muestra.js']) fs.copyFileSync(path.join(AQUI, archivo), path.join(LISTO, 'muestra', archivo))
fs.writeFileSync(path.join(LISTO, 'muestra/index.html'), lee('interfaz/index.html').replace('</head>', '<meta name="robots" content="noindex">\n<link rel="stylesheet" href="muestra.css">\n</head>').replace('</body>', '<script src="muestra.js"></script>\n</body>'))

const peso = dir => fs.readdirSync(dir, { withFileTypes: true }).reduce((n, x) => n + (x.isDirectory() ? peso(path.join(dir, x.name)) : fs.statSync(path.join(dir, x.name)).size), 0)
console.log(`${PAGINAS.length} páginas en ${path.relative(process.cwd(), LISTO) || '.'}, ${(peso(LISTO) / 1e6).toFixed(1)} MB${DESCARGA ? '' : '. Falta la dirección de la descarga (DESCARGA, en web/montar.mjs)'}`)

/* GitHub, Ko-fi, la descarga… Alguna página no contesta a los programas (403): esa hay que abrirla a mano */
if (process.argv.includes('--enlaces')) {
  const fuera = new Set(fs.readdirSync(LISTO).filter(f => f.endsWith('.html')).flatMap(f => [...fs.readFileSync(path.join(LISTO, f), 'utf8').matchAll(/<a [^>]*href="(https?:[^"]+)"/g)].map(m => m[1])))
  const van = await Promise.all([...fuera].map(async u => [u, await fetch(u, { signal: AbortSignal.timeout(15000) }).then(r => r.status, () => 'no contesta')]))
  const mal = van.filter(([, como]) => como !== 200)
  console.log(mal.length ? `${mal.length} de ${van.length} enlaces de fuera no van:\n${mal.map(([u, como]) => `  ${como}  ${u}`).join('\n')}` : `Los ${van.length} enlaces de fuera contestan`)
}
