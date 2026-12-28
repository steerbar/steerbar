'use strict'
/* Steerbar · los agentes
   Claude y ChatGPT vienen con Steerbar. A los demás los trae un plugin cada uno, y para el resto de
   la tarjeta son iguales: un botón, un color, sus conversaciones y lo que se puede hacer con él. */

/* `own`: es de los de casa y tiene su ventana en este ordenador. `can`: lo que se puede hacer desde
   aquí, que es escribirle (`write`) y empezar conversaciones (`new`). Ninguno sale de la lista
   aunque se apague su plugin, porque lo demás los nombra por su puesto en ella. */
const APPS = [
  { id: 'claude', name: 'Claude', color: '#ffad83', own: true, can: ['write', 'new'] },
  { id: 'chatgpt', name: 'ChatGPT', color: '#82b7ff', own: true, can: ['write', 'new'] },
]
const PLAIN = '#b4b4b4'      // el de uno que no dice su color
const may = (a, what) => APPS[a].can.includes(what)
const buttonOf = a => APPS[a].button ??= $(APPS[a].id)

/* El puesto de un agente. Al que no se conoce se le hace sitio con un aspecto neutro: lo suyo no
   puede salir como si fuera de Claude. Solo el plugin de Claude cuenta algo sin decir de quién es. */
function seat(id) {
  id ||= 'claude'
  const at = APPS.findIndex(app => app.id === id)
  if (at >= 0) return at
  const a = APPS.push({ id, name: id[0].toUpperCase() + id.slice(1), color: PLAIN, can: [] }) - 1
  state.push(newState())
  const b = APPS[a].button = el('button')
  b.type = 'button'
  // Con «app-» delante: el nombre lo elige quien hace el plugin, y podría ser el de otra pieza de aquí
  b.id = 'app-' + id
  b.hidden = true
  b.append(iconOf(a), el('i'))
  $('apps').append(b)
  wire(a)
  return a
}
const appOf = s => seat(s?.app)
const appOfId = id => appOf(sessions.get(id))

/* Los que hay encendidos, según el núcleo, y en su mismo orden */
function setAgents(list) {
  for (const app of APPS) app.on = false
  let place = APPS.filter(app => app.own).length
  for (const { id, name, color, icon, can, print } of list) {
    const a = seat(id), app = APPS[a]
    if (app.own) continue
    const drawn = app.icon === icon && app.print === print && app.name === name
    Object.assign(app, { name, color: color || PLAIN, icon, can: can ?? [], print, on: true })
    app.button.style.setProperty('--own', app.color)
    if (!drawn) app.button.firstElementChild.replaceWith(iconOf(a))
    const there = $('apps').children[place++]
    if (there !== app.button) $('apps').insertBefore(app.button, there ?? null)
  }
}

/* Cuáles se ven en la barra. De los de casa manda si están en este ordenador (`devices`); de los
   demás, que su plugin esté encendido. Uno con una conversación abierta se ve siempre. */
function syncApps() {
  APPS.forEach((one, a) => {
    if (one.own && !devices) return
    const st = state[a]
    buttonOf(a).hidden = !(ofApp(a).some(s => s.online) || (one.own
      ? devices[one.id] || st.draft || st.pinned || st.notices.some(needsReply) || (one.id === 'claude' ? plugin === 'ok' : gpt.hooks !== 'none')
      : one.on))
  })
  if (buttonOf(app).hidden && !input.value && !panel) {
    const first = connected()[0]
    if (first !== undefined) { app = first; input.value = state[first].draft }
  }
}
const connected = () => APPS.map((_, a) => a).filter(a => !buttonOf(a).hidden)

/* Viste la tarjeta, o la isla de al lado, con el color de un agente y con la apariencia elegida */
function dress(node, a) {
  const { id, color } = APPS[a]
  if (node.dataset.app !== id) node.dataset.app = id
  if (node.style.getPropertyValue('--own') !== color) node.style.setProperty('--own', color)
  wear(node, id)
}

/* ---------- Su dibujo ---------- */

const iconOf = a => { const app = APPS[a]; return app.own ? icon(app.id) : emblem(app) }

/* El que trae un plugin. Hay que pedírselo al núcleo, así que llega un momento después; si no trae
   ninguno, sale su inicial. */
function emblem({ id, name, icon: file, print }) {
  const s = document.createElementNS('http://www.w3.org/2000/svg', 'svg')
  s.setAttribute('viewBox', '0 0 24 24')
  const draw = picture => {
    if (picture) {
      s.classList.add('glyph')
      s.classList.toggle('own', !picture.inked)
      return s.style.setProperty('--icon', `url(${picture.url})`)
    }
    const ring = document.createElementNS(s.namespaceURI, 'circle'), letter = document.createElementNS(s.namespaceURI, 'text')
    for (const [k, v] of Object.entries({ cx: 12, cy: 12, r: 9.6 })) ring.setAttribute(k, v)
    for (const [k, v] of Object.entries({ x: 12, y: 16.6, 'text-anchor': 'middle' })) letter.setAttribute(k, v)
    letter.textContent = name[0].toUpperCase()
    s.append(ring, letter)
  }
  if (file) pictureOf(id, file, print).then(draw)
  else draw()
  return s
}
