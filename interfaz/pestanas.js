'use strict'
/* Steerbar · qué conversación se ve, y las pestañas para cambiar de una a otra */

/* ---------- Qué sesión se ve ---------- */

const ofApp = a => [...sessions.values()].filter(s => appOf(s) === a)

function shown(a) {
  const st = state[a], top = topNotice(a)
  if (st.draft && sessions.has(st.draftSession)) return sessions.get(st.draftSession)
  if (top && sessions.has(top.session)) return sessions.get(top.session)
  const pinned = chosen(a, st.pinned)
  if (pinned || st.pinned === NEW) return pinned
  // Sin elegir ninguna se queda en la que trabaja; al acabar pasa a la que siga trabajando
  // Una pestaña cerrada sigue conectada. Solo vuelve por elección o por un aviso pendiente.
  const visible = s => !hiddenTabs.has(a + keyOf(s)) && passesFilter(s)
  const previous = sessions.get(st.auto)
  const now = previous && visible(previous) ? previous : null
  if (now?.online && now.status !== 'idle') return now
  const busy = s => (s.online ? (s.status === 'idle' ? 1 : 2) : 0)
  const best = ofApp(a).filter(visible).sort((x, y) => busy(y) - busy(x) || (y.turn?.at ?? 0) - (x.turn?.at ?? 0))[0]
  const next = now && best && busy(now) === busy(best) ? now : best
  st.auto = next?.id ?? ''
  return next
}

/* ---------- Pestañas ---------- */

/* Una por conversación abierta de la aplicación que miras, en el orden en que han ido llegando. La
   que estás viendo se queda aunque se cierre. El agente se elige en la barra de al lado. */
const MOST = 5           // las que caben; con más, las otras se eligen en la lista
const strip = new Map(), places = new Map(), drafts = new Map(), hiddenTabs = new Set()   // pestañas cerradas a mano: no vuelven hasta que las reabres

/* De una que se lee de su ventana solo se sabe el título. La ventana de ChatGPT enseña una cada vez,
   así que su pestaña es la de la ventana, tenga la que tenga. */
const keyOf = s => (!s.id.startsWith('ventana-') ? s.id : s.app === 'chatgpt' ? 'ventana' : 'ventana:' + s.name)
const chosen = (a, key) => ofApp(a).filter(s => keyOf(s) === key).sort((x, y) => y.online - x.online || y.seen - x.seen)[0]
const NEW = 'nueva'      // la de una conversación que aún no existe

/* En cuál está la tarjeta. Si te necesita otra conversación, pasa a la suya. */
const at = a => { const s = shown(a); return s ? keyOf(s) : state[a].pinned }
const here = () => at(app)

function enter(a) {
  if (a !== app) Flow.stopDust()
  openPanel('')
  glow = null
  app = a
  input.value = state[a].draft
  refresh()
}

/* Cambia de aplicación y la deja donde estaba. Si allí te espera algo, es lo primero que se ve. */
function visit(a) {
  state[app].draft = input.value
  for (const n of state[a].notices) n.later = false
  enter(a)
}

/* Va a una conversación o, sin decir cuál, a la que toque. Cada una guarda lo que estabas
   escribiendo. Lo que te espere en otra queda para luego: su pestaña lo sigue diciendo. */
function go(a, key) {
  if (key) hiddenTabs.delete(a + key)   // volver a una conversación reabre su pestaña
  const st = state[a]
  state[app].draft = input.value
  if (st.draft) drafts.set(a + at(a), { draft: st.draft, draftFor: st.draftFor, draftSession: st.draftSession })
  Object.assign(st, { pinned: key, draft: '', draftFor: '', draftSession: '' })
  for (const n of st.notices) { const s = sessions.get(n.session); n.later = !!key && needsReply(n) && !!s && keyOf(s) !== key }
  const id = a + at(a)
  Object.assign(st, drafts.get(id))
  drafts.delete(id)
  enter(a)
}

/* Vuelve a enseñar la que toque, sin sacarte de donde estés */
function release(a) {
  state[a].pinned = ''
  for (const n of state[a].notices) n.later = false
}

/* Abre una pestaña para empezar una conversación. Se empieza al mandar el primer mensaje. */
const fresh = a => go(a, NEW)
let expected = null      // la que has empezado desde aquí y aún no ha salido
async function begin(a, text, from) {
  const command = crypto.randomUUID()
  sent.set(command, { session: NEW, app: a, text })
  expected = { app: a, until: Date.now() + 60000 }
  pop(a, { type: 'ack', session: NEW, message: command, status: 'queued', reason: '', text, from, bad: false }, 0)
  const r = await api('/ui/new', { app: APPS[a].id, id: command, text })
  if (!r.ok) unsent(command, r.reason + '.')
}
/* La primera que aparece después es esa: la tarjeta va a ella, si no te has ido a otra */
function welcome(a, s) {
  if (expected?.app !== a || Date.now() > expected.until) return
  expected = null
  for (const n of state[a].notices) if (n.session === NEW) n.session = s.id
  if (!state[a].pinned || state[a].pinned === NEW) { release(a); state[a].pinned = keyOf(s) }
}

/* Quita la de una conversación cerrada o la de una que no has llegado a empezar */
function shut(key) {
  const tab = strip.get(app + key)
  if (tab) closingTabs.set(tab, buttonOf(app))
  hiddenTabs.add(app + key)   // cerrar una pestaña la oculta, aunque la sesión siga online
  const s = key === NEW ? null : chosen(app, key)
  if (key === NEW) { drafts.delete(app + NEW); if (here() === NEW) input.value = state[app].draft = '' }
  if (here() === key) go(app, '')
  if (s && !s.online) api('/ui/forget', { session: s.id })
  refresh()
}

/* Lo que avisa la pestaña de una que no miras: que te espera, que ha acabado y no la has visto, o
   que trabaja */
const alertOf = s => (markOf(s) === 'done' && !unseen.has(s.id) ? '' : markOf(s))
const loudest = list => ['wait', 'done', 'busy'].find(look => list.some(s => alertOf(s) === look)) ?? ''

/* Las que tocan en una aplicación: [clave, sesión]. Una nueva a medio escribir también tiene la suya */
function tabsOf(a) {
  const now = at(a), keys = new Set(ofApp(a).filter(s => (s.online && passesFilter(s)) || keyOf(s) === now).map(keyOf))
  for (const key of keys) if (!places.has(a + key)) places.set(a + key, places.size)
  const list = [...keys].filter(key => !hiddenTabs.has(a + key) || key === now).sort((x, y) => places.get(a + x) - places.get(a + y)).map(key => [key, chosen(a, key)])
  return now === NEW || drafts.has(a + NEW) ? [...list, [NEW]] : list
}

/* Si no caben todas, se quedan la que miras, las que avisan de algo y las que ya estaban */
function fitting(all, now) {
  if (all.length <= MOST) return all
  const worth = ([key, s]) => (key === now || !s ? 9 : ['', 'busy', 'done', 'wait'].indexOf(alertOf(s)) * 2) + strip.has(app + key)
  const best = [...all].sort((x, y) => worth(y) - worth(x) || (y[1]?.turn?.at ?? 0) - (x[1]?.turn?.at ?? 0)).slice(0, MOST - 1)
  return all.filter(t => best.includes(t))
}

let lastOnId = ''
const closingTabs = new WeakMap()

// Al volver enseguida desde otro proveedor, la pestaña nueva no debe heredar la salida de la anterior.
function removeTab(id, tab) {
  const target = closingTabs.get(tab)
  closingTabs.delete(tab)
  const rect = tab.getBoundingClientRect()
  const animate = rect.width && !document.documentElement.classList.contains('calm')
  const air = $('air'), origin = animate && air.getBoundingClientRect()
  strip.delete(id)
  delete drawn['tab' + id]
  tab.remove()
  if (!animate) return
  const ghost = tab.cloneNode(true)
  ghost.inert = true
  ghost.ariaHidden = 'true'
  ghost.className = 'tab-exit' + (tab.classList.contains('on') ? ' on' : '')
  Object.assign(ghost.style, { left: rect.left - origin.left + 'px', top: rect.top - origin.top + 'px', width: rect.width + 'px', height: rect.height + 'px' })
  air.append(ghost)
  if (target === buttonOf(app) && Flow.dust(ghost, target, air)) return
  const animation = ghost.animate({ transform: ['none', 'scale(.7) translateY(8px)'], opacity: [1, 0] }, { duration: 220, easing: 'ease-out' })
  animation.onfinish = animation.oncancel = () => ghost.remove()
}

function newTab(key) {
  const tab = el('div', 'tab'), look = el('button', 'look'), cross = el('button', 'shut')
  look.type = cross.type = 'button'
  look.oncontextmenu = e => {
    if (key === NEW || e.shiftKey) return
    e.preventDefault()
    editSession(chosen(app, key))
  }
  look.onclick = () => {
    if (here() === key) openPanel('sessions')
    else go(app, key)
  }
  // Click del medio (auxclick, button 1): cerrar la pestaña, como en un navegador
  tab.addEventListener('auxclick', e => { if (e.button === 1) { e.preventDefault(); shut(key) } })
  look.append(...(key === 'ventana' ? [icon('bolt')] : []), el('span', 'name'), el('i'))
  cross.onclick = () => shut(key)
  cross.append(icon('close'))
  cross.title = cross.ariaLabel = 'Quitar esta pestaña'
  tab.append(look, cross)
  return tab
}

function drawTabs() {
  const now = here(), all = tabsOf(app), list = fitting(all, now), rest = all.filter(t => !list.includes(t)).map(([, s]) => s), ids = new Set(list.map(([key]) => app + key))
  const pending = separateRequests(), tab = $('approvals')
  tab.hidden = !pending.length
  tab.classList.toggle('on', panel === 'approvals')
  tab.setAttribute('aria-expanded', String(panel === 'approvals'))
  tab.title = tab.ariaLabel = 'Solicitudes pendientes · ' + pending.length
  tab.lastElementChild.textContent = pending.length > 9 ? '9+' : pending.length
  const prevTab = lastOnId ? strip.get(lastOnId) : null
  for (const [id, tab] of strip) if (!ids.has(id)) removeTab(id, tab)
  const motion = !document.documentElement.classList.contains('calm')
  // El título de la que miras ya sale en la tarjeta: con muchas, el sitio es para leer las otras
  const wide = [190, 190, 170, 136, 106][list.length] ?? 84
  const room = preferences.width - 30 - 42 - (rest.length ? 40 : 0) - 48 - Math.max(0, list.length - 1) * 32
  $('tabs').style.setProperty('--wide', (pending.length ? Math.max(32, Math.min(wide, room)) : wide) + 'px')
  let next = $('tabs').firstElementChild
  for (const [key, s] of list) {
    const id = app + key, on = key === now, title = s ? called(s) : 'Nueva', look = on || !s ? '' : alertOf(s)
    const fresh = !strip.has(id)
    if (fresh) strip.set(id, newTab(key))
    const tab = strip.get(id)
    closingTabs.delete(tab)
    if (tab === next) next = tab.nextElementSibling
    else next.before(tab)
    if (fresh && motion) tab.animate([{ transform: 'translateY(8px) scale(.7)' }, { transform: 'none' }], Move.spring(.35, .3))
    tab.classList.toggle('on', on)
    tab.classList.toggle('away', !s?.online)
    tab.firstChild.title = on ? 'Cambiar de conversación' : s ? title + ' · ' + statusOf(s)[0] : title
    once('tab' + id, [title, look], () => {
      tab.querySelector('.name').textContent = title
      tab.querySelector('.look>i').className = look && 'mark ' + look
    })
  }
  // Al cambiar de activa, la nueva se hincha con muelle y la anterior se recoge
  const active = now ? app + now : ''
  if (motion && active !== lastOnId) {
    const cur = strip.get(active)
    if (cur) cur.animate([{ transform: 'scale(.9)' }, { transform: 'none' }], Move.spring(.35, .3))
    if (prevTab && prevTab !== cur) prevTab.animate([{ transform: 'scale(1.05)' }, { transform: 'none' }], Move.spring(.35, .3))
  }
  lastOnId = active
  $('others').hidden = !rest.length
  $('others').title = $('others').ariaLabel = rest.length === 1 ? 'Otra conversación' : 'Otras ' + rest.length + ' conversaciones'
  const hidden = loudest(rest)
  $('others').lastElementChild.className = hidden && 'mark ' + hidden
  APPS.forEach(({ name }, a) => {
    const look = a === app ? '' : state[a].notices.some(n => n.separate) ? 'wait' : loudest(ofApp(a)), b = buttonOf(a)
    b.classList.toggle('on', a === app)
    b.ariaPressed = String(a === app)
    b.title = b.ariaLabel = name + ({ wait: ': te espera', done: ': ha terminado', busy: ': trabajando' }[look] ?? '')
    b.lastElementChild.className = look && 'mark ' + look
  })
  drawFace()
}
