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
  const visible = s => !isShut(s) && attended(s)
  const previous = sessions.get(st.auto)
  const now = previous && visible(previous) ? previous : null
  if (now?.online && now.status !== 'idle') return now
  const busy = s => (s.online ? (s.status === 'idle' ? 1 : 2) : 0)
  const best = ofApp(a).filter(visible).sort((x, y) => busy(y) - busy(x) || (y.turn?.at ?? 0) - (x.turn?.at ?? 0))[0]
  // With the open ones hidden it doesn't jump to a finished one: the card says there are no tabs
  const next = now && best && busy(now) === busy(best) ? now : best?.online || !shutTalks(a).length ? best : undefined
  st.auto = next?.id ?? ''
  return next
}

/* In automatic mode it goes by itself to the one that is working or needs you. With every tab closed there is
   nowhere to go, and it counts as off: turning it on is what brings them back. */
const automatic = a => !state[a].pinned && (!!shown(a) || !shutTalks(a).length)
function setAutomatic(on) {
  if (on) for (const s of ofApp(app)) hiddenTabs.delete(app + keyOf(s))
  go(app, on ? '' : here(), false, true)
}

/* ---------- Pestañas ---------- */

/* Una por conversación abierta de la aplicación que miras, en el orden en que han ido llegando. La
   que estás viendo se queda aunque se cierre. El agente se elige en la barra de al lado. */
const MOST = 5           // las que caben; con más, las otras se eligen en la lista
const strip = new Map(), places = new Map(), drafts = new Map(), hiddenTabs = new Set()   // pestañas cerradas a mano: no vuelven hasta que las reabres
const myTabs = new Set() // the ones you opened, from first to last: they stay until you close them

/* De una que se lee de su ventana solo se sabe el título. La ventana de ChatGPT enseña una cada vez,
   así que su pestaña es la de la ventana, tenga la que tenga. */
const keyOf = s => (!s.id.startsWith('ventana-') ? s.id : s.app === 'chatgpt' ? 'ventana' : 'ventana:' + s.name)
const isShut = s => hiddenTabs.has(appOf(s) + keyOf(s))
/* The ones still open whose tab is closed */
const shutTalks = a => ofApp(a).filter(s => s.online && isShut(s))
const chosen = (a, key) => ofApp(a).filter(s => keyOf(s) === key).sort((x, y) => y.online - x.online || y.seen - x.seen)[0]
const NEW = 'nueva'      // la de una conversación que aún no existe

/* En cuál está la tarjeta. Si te necesita otra conversación, pasa a la suya. */
const at = a => { const s = shown(a); return s ? keyOf(s) : state[a].pinned }
const here = () => at(app)

function enter(a, stay = false) {
  if (a !== app) Flow.stopDust()
  if (panel !== 'result' && !stay) openPanel('')      // the result doesn't belong to the one you are looking at: it stays there until you close it
  glow = null
  app = a
  looked = true
  input.value = state[a].draft
  refresh()
}

/* Cambia de aplicación y la deja donde estaba. Si allí te espera algo, es lo primero que se ve. */
function visit(a) {
  state[app].draft = input.value
  for (const n of state[a].notices) n.later = false
  enter(a)
}

/* Goes to a conversation or, without saying which, to the one that should come next. Each one keeps what you
   were typing. What is waiting for you in another one is left for later: its tab keeps saying so. With `opens`
   a tab that wasn't there comes out; with `stay` the panel isn't closed. */
function go(a, key, opens = !strip.has(a + key), stay = false) {
  if (key && opens) {
    // It opens next to the one you leave, not in its place: that one may have been there only because you were
    // looking at it
    const now = at(a), s = chosen(a, now)
    if (s && !hasTab(s) && !isShut(s)) myTabs.add(a + now)
    myTabs.delete(a + key)
    myTabs.add(a + key)
  }
  if (key) hiddenTabs.delete(a + key)   // volver a una conversación reabre su pestaña
  const st = state[a]
  state[app].draft = input.value
  if (st.draft) drafts.set(a + at(a), { draft: st.draft, draftFor: st.draftFor, draftSession: st.draftSession })
  Object.assign(st, { pinned: key, draft: '', draftFor: '', draftSession: '' })
  for (const n of st.notices) { const s = sessions.get(n.session); n.later = !!key && needsReply(n) && !!s && keyOf(s) !== key }
  const id = a + at(a)
  Object.assign(st, drafts.get(id))
  drafts.delete(id)
  enter(a, stay)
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
  // It takes the place of the one that hadn't been started. The one from ChatGPT's window may have been closed
  // before.
  myTabs.delete(a + NEW)
  myTabs.add(a + keyOf(s))
  hiddenTabs.delete(a + keyOf(s))
  if (!state[a].pinned || state[a].pinned === NEW) { release(a); state[a].pinned = keyOf(s) }
}

/* Quita la de una conversación cerrada o la de una que no has llegado a empezar */
function shut(key) {
  const tab = strip.get(app + key)
  if (tab) closingTabs.set(tab, buttonOf(app))
  hiddenTabs.add(app + key)   // cerrar una pestaña la oculta, aunque la sesión siga online
  myTabs.delete(app + key)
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

/* It has a tab without you opening it: every open conversation, except the ones a program launches */
const hasTab = s => s.online && attended(s)

/* The ones an application should show: [key, session]. One that hasn't been started has its own too */
function tabsOf(a) {
  const now = at(a), keys = new Set(ofApp(a).filter(s => hasTab(s) || myTabs.has(a + keyOf(s)) || keyOf(s) === now).map(keyOf))
  for (const key of keys) if (!places.has(a + key)) places.set(a + key, places.size)
  const list = [...keys].filter(key => !hiddenTabs.has(a + key) || key === now || awaits(chosen(a, key))).sort((x, y) => places.get(a + x) - places.get(a + y)).map(key => [key, chosen(a, key)])
  return now === NEW || drafts.has(a + NEW) || myTabs.has(a + NEW) ? [...list, [NEW]] : list
}

/* If they don't all fit, the ones kept are the one you are looking at, the ones you opened, the ones with
   something to say and the ones already there. If you opened more than fit, the first ones move to the arrow. */
function fitting(all, now) {
  if (all.length <= MOST) return all
  const mine = [...myTabs], turn = ([key]) => mine.indexOf(app + key)
  const worth = t => (t[0] === now || !t[1] ? 20 : turn(t) >= 0 ? 10 : ['', 'busy', 'done', 'wait'].indexOf(alertOf(t[1])) * 2) + strip.has(app + t[0])
  const best = [...all].sort((x, y) => worth(y) - worth(x) || turn(y) - turn(x) || (y[1]?.turn?.at ?? 0) - (x[1]?.turn?.at ?? 0)).slice(0, MOST - 1)
  return all.filter(t => best.includes(t))
}

let lastOnId = '', lastRow = ''
const closingTabs = new WeakMap()

/* The one you close turns to dust; the one that ends by itself just fades. Returns how long until its place is
   free. When quickly coming back from another provider, the new tab must not inherit the exit of the old one. */
function bye(tab, ghost) {
  const target = closingTabs.get(tab)
  closingTabs.delete(tab)
  return target === buttonOf(app) && Flow.dust(ghost, target, $('air'), Move.settling($('tabs'))) || 0
}

function newTab(key) {
  const tab = el('div', 'tab'), look = el('button', 'look'), cross = el('button', 'shut')
  look.type = cross.type = 'button'
  look.oncontextmenu = e => {
    if (key === NEW || e.shiftKey) return
    e.preventDefault()
    editSession(chosen(app, key))
  }
  /* One click goes to it and, if you were already looking at it, opens the list; two bring up the application
     or the terminal it is in. That's why clicking the one you are looking at waits to see if another click
     comes, like the buttons on the bar. */
  const apart = () => shell && APPS[app].own && key !== NEW
  look.onclick = e => {
    clearTimeout(appClick)
    if (e.detail > 1) return
    if (here() !== key) return go(app, key)
    if (!apart() || !e.detail) return openPanel('sessions')
    const before = panel
    appClick = setTimeout(() => { if (kept && here() === key && panel === before) openPanel('sessions') }, 310)
  }
  look.ondblclick = () => {
    clearTimeout(appClick)
    if (!apart()) return
    const s = chosen(app, key)
    if (!s?.terminal || s.online) return showAgent(app, s)
    // Its terminal is gone, and the application doesn't have it
    agentMessage = tr('session.closed')
    if (panel !== 'agentError') openPanel('agentError')
  }
  // Click del medio (auxclick, button 1): cerrar la pestaña, como en un navegador
  tab.addEventListener('auxclick', e => { if (e.button === 1) { e.preventDefault(); shut(key) } })
  look.append(...(key === 'ventana' ? [icon('bolt')] : []), el('span', 'name'), el('i'))
  cross.onclick = () => shut(key)
  cross.append(icon('close'))
  tab.append(look, cross)
  return tab
}

function drawTabs() {
  const now = here(), all = tabsOf(app), list = fitting(all, now), rest = all.filter(t => !list.includes(t)).map(([, s]) => s), pending = separateRequests()
  // The row only moves if something its widths depend on changes
  const row = JSON.stringify([app, now, preferences.width, preferences.shortTitles, rest.length > 0, pending.length > 0, list.map(([key, s]) => [key, s && called(s), s && alertOf(s)])])
  const draw = () => layTabs(now, list, rest, pending)
  if (row === lastRow) draw(); else Move.row($('tabs'), draw, bye)
  lastRow = row
  APPS.forEach(({ name }, a) => {
    const look = a === app ? '' : state[a].notices.some(n => n.separate) ? 'wait' : loudest(ofApp(a).filter(attended)), b = buttonOf(a)
    b.classList.toggle('on', a === app)
    b.ariaPressed = String(a === app)
    b.ariaLabel = look ? tr('tabs.' + look, { name }) : name
    b.title = b.ariaLabel + '\n' + tr(shell && APPS[a].own ? 'hint.app' : 'hint.settings')
    b.lastElementChild.className = look && 'mark ' + look
  })
  drawFace()
}

function layTabs(now, list, rest, pending) {
  const ids = new Set(list.map(([key]) => app + key)), tab = $('approvals')
  tab.hidden = !pending.length
  tab.classList.toggle('on', panel === 'approvals')
  tab.setAttribute('aria-expanded', String(panel === 'approvals'))
  tab.title = tab.ariaLabel = tr('tabs.pending', { count: pending.length })
  tab.lastElementChild.textContent = pending.length > 9 ? '9+' : pending.length
  const prevTab = lastOnId ? strip.get(lastOnId) : null
  const motion = !document.documentElement.classList.contains('calm')
  for (const [id, tab] of strip) if (!ids.has(id)) { strip.delete(id); delete drawn['tab' + id]; tab.remove() }
  // El título de la que miras ya sale en la tarjeta: con muchas, el sitio es para leer las otras
  const wide = [190, 190, 170, 136, 106][list.length] ?? 84
  const room = preferences.width - 30 - 42 - (rest.length ? 40 : 0) - (pending.length ? 48 : 0) - Math.max(0, list.length - 1) * 32
  const most = Math.max(32, Math.min(wide, room))
  $('tabs').style.setProperty('--wide', most + 'px')
  $('tabs').classList.toggle('short', preferences.shortTitles)
  $('tabs').classList.toggle('many', preferences.shortTitles && crowded(list))
  const names = tabNames(list, now, room + 6 + Math.max(0, list.length - 1) * 30, most)
  const past = e => { while (e.classList.contains('tab-gap')) e = e.nextElementSibling; return e }      // the gap left by one that is leaving
  let next = past($('tabs').firstElementChild)
  for (const [key, s] of list) {
    const id = app + key, on = key === now, title = s ? called(s) : tr('tabs.new'), name = names.get(key), look = on || !s ? '' : alertOf(s)
    if (!strip.has(id)) strip.set(id, newTab(key))
    const tab = strip.get(id)
    closingTabs.delete(tab)
    if (tab === next) next = past(tab.nextElementSibling)
    else next.before(tab)
    tab.classList.toggle('on', on)
    tab.classList.toggle('away', !s?.online)
    tab.lastElementChild.title = tab.lastElementChild.ariaLabel = tr('tabs.remove')
    const more = s && tr(shell && APPS[app].own ? 'hint.tab' : 'hint.more')
    tab.firstChild.title = [on ? tr('tabs.switch') : s ? title + ' · ' + statusOf(s)[0] : title, more].filter(Boolean).join('\n')
    once('tab' + id, [title, name, look], () => {
      tab.firstChild.ariaLabel = title
      tab.querySelector('.name').textContent = name
      tab.querySelector('.look>i').className = look && 'mark ' + look
    })
  }
  // When the active one changes, the title of the new one springs up and the previous one shrinks back
  const active = now ? app + now : ''
  if (motion && active !== lastOnId) {
    const cur = strip.get(active)
    if (cur) cur.firstChild.animate([{ transform: 'scale(.9)' }, { transform: 'none' }], Move.spring(.35, .3))
    if (prevTab && prevTab !== cur) prevTab.firstChild.animate([{ transform: 'scale(1.05)' }, { transform: 'none' }], Move.spring(.35, .3))
  }
  lastOnId = active
  $('others').hidden = !rest.length
  $('others').title = $('others').ariaLabel = tr('tabs.others', { count: rest.length })
  const hidden = loudest(rest)
  $('others').lastElementChild.className = hidden && 'mark ' + hidden
}
