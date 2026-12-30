'use strict'
/* Steerbar · el lienzo
   La ventana que se abre al lado de la tarjeta: enseña una captura en grande (visor.js) o una página de un plugin
   (editor.js). Aquí está lo de las dos: la conexión, la barra de arriba, moverla y lo que se pregunta.

   Tiene su propia clave, que sirve para mirar capturas y escribir en páginas y para nada más. Lo que hay en una nota
   puede venir de cualquier sitio, y desde aquí no se aprueba ningún permiso. */

const $ = id => document.getElementById(id)
const clamp = (x, low, high) => Math.min(high, Math.max(low, x))
function icon(name) {
  const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg'), use = document.createElementNS(s.namespaceURI, 'use')
  use.setAttribute('href', '#i-' + name)
  s.append(use)
  return s
}
function button(text, cls, act) {
  const b = el('button', cls, text)
  b.type = 'button'
  b.onclick = act
  return b
}

/* ---------- Conexión con el núcleo ---------- */

/* La clave llega detrás de # y se quita de la vista nada más leerla */
const KEEP = 'steerbar-lienzo'
const key = location.hash.slice(1) || sessionStorage.getItem(KEEP) || ''
if (location.hash) {
  sessionStorage.setItem(KEEP, key)
  history.replaceState(null, '', location.pathname)
}
const headers = { authorization: 'Bearer ' + key }

async function ask(path, body) {
  try {
    const r = await fetch('/canvas/' + path, { method: 'POST', headers: { ...headers, 'content-type': 'application/json' }, body: JSON.stringify(body) })
    const data = await r.json().catch(() => ({}))
    return r.ok ? { ok: true, ...data } : { ok: false, status: r.status, reason: explain(data.reason) || tr('network.unavailable') }
  } catch {
    return { ok: false, reason: tr('network.unavailable') }
  }
}
/* Una imagen, o nada si ya no está */
async function fetchPicture(path, body) {
  const r = await fetch('/canvas/' + path, body ? { method: 'POST', headers: { ...headers, 'content-type': 'application/json' }, body: JSON.stringify(body) } : { headers }).catch(() => null)
  return r?.ok ? r.blob() : null
}
const downloadArt = (plugin, file) => fetchPicture('addon/' + [plugin, ...file.split(/[\\/]/)].map(encodeURIComponent).join('/'))
/* Lo que se le pide a la ventana. En un navegador no hay, y no pasa nada. */
const order = (what, more) => ask('shell', { do: what, ...more })
const openLink = async url => { if ((await ask('link', { url })).status === 404) window.open(url, '_blank', 'noopener') }

async function listen() {
  while (true) {
    try {
      const r = await fetch('/canvas/events', { headers })
      // Steerbar se ha vuelto a abrir, y esta ventana es de antes
      if (r.status === 401) return complain(tr('network.restart'))
      const reader = r.body.pipeThrough(new TextDecoderStream()).getReader()
      for (let rest = ''; ;) {
        const { value, done } = await reader.read()
        if (done) break
        const lines = (rest + value).split('\n')
        rest = lines.pop()
        for (const line of lines) {
          const m = JSON.parse(line)
          NEWS[m.type]?.(m)
        }
      }
    } catch (e) { console.warn('El lienzo ha perdido a Steerbar', e) }
    await new Promise(r => setTimeout(r, 1000))
  }
}

/* ---------- Novedades ---------- */

let shell = false, seen = 0, plugins = []
/* Lo que cada plugin tiene escrito, y si deja empezar otra página */
const homes = new Map()
const pluginOf = id => plugins.find(x => x.id === id)
const nameOf = id => { const x = pluginOf(id); return x ? textOf(x, 'name') : id }

const NEWS = {
  hello(m) {
    shell = m.shell
    document.documentElement.classList.toggle('shell', shell)
    NEWS.language(m)
    homes.clear()
    for (const home of m.pages) homes.set(home.plugin, home)
    NEWS.addons(m)
    NEWS.canvas(m.canvas)
  },
  /* Solo cuenta lo que pide la tarjeta. Lo que cuenta el propio lienzo vuelve con el mismo número. */
  canvas({ turn, show }) {
    if (turn === seen) return
    seen = turn
    if (show) turnTo(show)
  },
  addons(m) {
    plugins = m.addons.all
    skin = m.addons.skin
    for (const id of homes.keys()) if (pluginOf(id)?.state !== 'on') homes.delete(id)
    dress()
    Viewer.news()
    Editor.news()
  },
  pages(m) {
    homes.set(m.plugin, m)
    Viewer.news()
    Editor.news()
  },
  language(m) {
    applyLanguage(m.language || 'auto')
    dress()
    Viewer.news()
    Editor.news()
  },
}

/* ---------- Lo que enseña ---------- */

let whose = ''       // de qué agente o de qué plugin es
let step = 0         // cambia con cada cosa que se abre: lo que llegue de la anterior ya no vale

function dress() {
  wear($('canvas'), whose)
}

/* Se abre lo que pida la tarjeta. Antes se guarda lo que se estuviera escribiendo y, si no se puede, no se va a
   ningún sitio: ahí es donde está. */
async function turnTo(show) {
  Pop.close()
  if (Editor.stay(show)) return
  const mine = ++step
  if (!await Editor.leave(() => turnTo(show)) || mine !== step) return
  Viewer.leave()
  complain('')
  if (show.kind === 'shots') Viewer.shots(show)
  else Editor.open(show.plugin, show.page)
}

async function shut() {
  const mine = ++step
  Pop.close()
  if (!await Editor.leave(shut) || mine !== step) return
  Viewer.leave()
  complain('')
  await order('close')
  if (!shell) window.close()
}

/* Qué se ve: `view`, `page` o nada. `who` es su dibujo, si lo tiene. */
function stand(what, { of = whose, name = '', who = null, back = null } = {}) {
  whose = of
  for (const id of ['view', 'page']) $(id).hidden = what !== id
  $('for-shots').hidden = what !== 'view'
  $('for-page').hidden = what !== 'page'
  $('name').textContent = name
  $('who').hidden = !who
  $('who').replaceChildren(...(who ? [who] : []))
  $('back').hidden = !back
  $('back').onclick = back
  $('state').textContent = ''
  dress()
}

/* Algo ha ido mal: qué, y lo que se puede hacer */
function complain(why, ...actions) {
  $('wrong').hidden = !why
  $('wrong').replaceChildren(...(why ? [el('p', '', why), ...actions.map(([text, act]) => button(text, 'link', act))] : []))
}

/* ---------- Lo que se pregunta ---------- */

/* Una cajita junto a lo que se ha pulsado. Se va al pulsar fuera, con Escape o al contestar. */
const Pop = {
  gone: null,
  open(near, inside, gone = null) {
    Pop.close()
    const pop = $('pop')
    pop.replaceChildren(...inside)
    pop.hidden = false
    const room = $('canvas').getBoundingClientRect(), box = near.getBoundingClientRect?.() ?? near
    const x = clamp(box.left - room.left, 10, room.width - pop.offsetWidth - 10), under = box.bottom - room.top + 6
    pop.style.left = x + 'px'
    pop.style.top = (under + pop.offsetHeight < room.height - 8 ? under : Math.max(8, box.top - room.top - pop.offsetHeight - 6)) + 'px'
    Pop.gone = gone
  },
  close() {
    if ($('pop').hidden) return
    $('pop').hidden = true
    const { gone } = Pop
    Pop.gone = null
    gone?.()
  },
}

/* ---------- La ventana ---------- */

const hold = (e, edges = '') => { if (!e.button) order('hold', { edges, x: e.clientX, y: e.clientY }) }
$('bar').addEventListener('pointerdown', e => { if (!e.target.closest('button')) hold(e) })
for (const edge of document.querySelectorAll('.edge')) edge.addEventListener('pointerdown', e => hold(e, edge.dataset.edges))
$('close').onclick = shut
/* Alt + F4: la ventana espera a que se guarde lo que haya */
document.addEventListener('close', shut)
document.addEventListener('pointerdown', e => { if (!$('pop').contains(e.target)) Pop.close() }, true)
/* Pulsar un botón, o cogerla para moverla, no te saca de lo que escribes */
document.addEventListener('mousedown', e => { if (!e.target.closest('#paper, input, .to')) e.preventDefault() })
/* El menú de Windows, solo donde sirve: corregir y pegar en un texto, o copiar una imagen. En lo demás traería
   «Actualizar», que se llevaría lo que se esté escribiendo. */
document.addEventListener('contextmenu', e => { if (shell && !e.target.closest('#paper, input, .to, #picture')) e.preventDefault() })
document.addEventListener('keydown', e => {
  if (e.key !== 'Escape' || $('pop').hidden) return
  e.stopPropagation()
  Pop.close()
}, true)

/* Cuando ya están todos los archivos: lo primero que llega los necesita */
addEventListener('DOMContentLoaded', () => { if (key) listen() })
