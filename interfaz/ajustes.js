'use strict'
/* Steerbar · settings
   Everything you can choose is here, in five sections and with no menus in between. Agents, look and general
   live in this file; plugins, in plugins.js, and voice, in voz.js. */

/* Which section you are in, which row you have expanded, which inner page you are on and which plugin you said
   you want to remove */
const setting = { section: 'agents', sheet: '', page: '', sure: '' }
/* For each section, `data` says what it depends on, `draw` draws it and `open` asks for whatever is needed on
   arrival */
const SECTIONS = {}
const SECTION_ORDER = ['agents', 'plugins', 'look', 'voice', 'general']
const inSettings = section => panel === 'settings' && setting.section === section

function openSettings(section = setting.section, sheet = '', page = '') {
  Object.assign(setting, { section, sheet, page, sure: '' })
  if (panel !== 'settings') return openPanel('settings')
  scroll.scrollTop = 0
  drawn.panel = ''
  SECTIONS[section].open?.()
  refresh()
}

panels.settings = {
  title: () => tr('settings.title'),
  open: () => SECTIONS[setting.section].open?.(),
  data: () => [setting, SECTIONS[setting.section].data()],
  draw: () => SECTIONS[setting.section].draw(),
}

/* The sections, always in view above their content */
function drawSections() {
  const box = $('sections')
  box.hidden = panel !== 'settings'
  if (box.hidden) return
  once('sections', 0, () => box.replaceChildren(...SECTION_ORDER.map(id => {
    const b = button(tr('settings.' + id), '', () => openSettings(id))
    b.setAttribute('role', 'tab')
    b.setAttribute('aria-controls', 'scroll')
    b.dataset.section = id
    return b
  })))
  for (const b of box.children) {
    const on = b.dataset.section === setting.section
    b.ariaSelected = String(on)
    b.tabIndex = on ? 0 : -1
  }
}
$('sections').addEventListener('keydown', e => {
  const step = { ArrowLeft: -1, ArrowRight: 1 }[e.key]
  if (!step) return
  e.preventDefault()
  const all = [...$('sections').children], next = all[(all.indexOf(e.target) + step + all.length) % all.length]
  next.focus()
  openSettings(next.dataset.section)
})

/* The window asks for it from the icon next to the clock */
document.addEventListener('settings', () => { kept = opened = true; openSettings() })

/* ---------- The building blocks ---------- */

/* The switch. It is redrawn from scratch every time, so it remembers its state to show the movement. */
const knobs = new Map()
function knob(key, on) {
  const sign = el('i', 'knob' + (on ? ' on' : '') + (knobs.has(key) && knobs.get(key) !== on ? ' turned' : ''))
  knobs.set(key, on)
  return sign
}
function asSwitch(b, key, on) {
  b.setAttribute('role', 'switch')
  b.ariaChecked = String(on)
  b.dataset.key = key
  return b
}
/* A yes or no option: the whole row can be clicked */
const option = (key, title, note, on, fn) => asSwitch(entry(null, title, knob(key, on), note, fn, 'bare set'), key, on)
/* What can or can't be done, with nothing to click */
const ability = (title, note, right) => entry(null, title, right, note, null, 'bare set')
const tick = on => { const s = icon('check'); s.classList.add('tick'); s.classList.toggle('on', on); return s }
const later = () => el('span', 'later', tr('agents.notYet'))

/* A row that shows its content below when clicked. On the right, its switch or whatever `right` says. It is also
   redrawn from scratch, so it remembers which one was open: only a new one unfolds. */
let unfolded = ''
function folder(id, sign, title, note, { on, flip, right, busy, alert }, draw) {
  const open = setting.sheet === id, box = el('div', 'folder' + (flip ? '' : ' plain'))
  const head = entry(sign, title, right, note, () => {
    Object.assign(setting, { sheet: open ? '' : id, sure: '' })
    refresh()
    if (!open) requestAnimationFrame(() => reveal(id))
  })
  head.children[1].append(icon('next'))
  head.ariaExpanded = String(open)
  head.dataset.key = 'row-' + id
  head.lastElementChild.classList.toggle('alert', !!alert && !!note)
  box.append(head)
  if (flip) {
    const b = asSwitch(button('', 'flip', () => flip(!on)), 'on-' + id, on)
    b.ariaLabel = title
    b.disabled = !!busy
    b.append(knob('on-' + id, on))
    box.append(b)
  }
  if (!open) {
    if (unfolded === id) unfolded = ''
    return [box]
  }
  const sheet = el('div', unfolded === id ? 'sheet' : 'sheet fresh')
  unfolded = id
  sheet.dataset.sheet = id
  sheet.append(...draw())
  return [box, sheet]
}
/* If the expanded content ends up below the fold, scrolls it up just enough without losing sight of its row */
function reveal(id) {
  const sheet = [...scroll.querySelectorAll('.sheet')].find(one => one.dataset.sheet === id)
  if (!sheet) return
  const view = scroll.getBoundingClientRect(), row = sheet.previousElementSibling.getBoundingClientRect()
  scroll.scrollTop += clamp(sheet.getBoundingClientRect().bottom + 10 - view.bottom, 0, Math.max(0, row.top - view.top))
}
/* Turning a row on shows what it has inside, and turning it off puts it away */
function showSheet(id, on) {
  setting.sheet = on ? id : setting.sheet === id ? '' : setting.sheet
  refresh()
  if (on) requestAnimationFrame(() => reveal(id))
}
const goBack = (to, page) => { const b = button(tr('common.back'), 'link back', () => openSettings(setting.section, to, page)); b.prepend(icon('next')); return b }
const wrong = reason => reason ? [el('p', 'hint error', reason)] : []

/* ---------- Agents ---------- */

let turning = ''      // the one being turned on or off
async function followAgent(id, on) {
  if (turning) return
  turning = id
  pluginError = ''
  refresh()
  const r = await api('/ui/agent', { id, on })
  turning = ''
  if (r.ok) setHouse(r)
  else pluginError = tr('connection.error', { reason: r.reason })
  if (r.ok) showSheet(id, on)
  else refresh()
}

const isFound = id => id === 'claude' ? !!devices?.claude || terminal || plugin !== 'missing' : !!devices?.chatgpt || gpt.hooks !== 'none'
const coloured = (sign, color) => { sign.classList.add('agent'); sign.style.setProperty('--own', color); return sign }
/* What can be done with one, in a single line */
function abilities(can) {
  const all = [tr('can.see'), can.includes('write') && tr('can.write'), can.includes('ask') && tr('can.ask')].filter(Boolean)
  return all.length > 1 ? joined.format(all) : tr('can.only')
}

/* The built-in ones. For each: what it says below the name, whether there is something to do and what shows
   when it is clicked */
const HOUSE = {
  claude: {
    state: () => plugin === 'ok' ? [abilities(['write', 'ask'])] : [plugin === 'old' ? tr('empty.update') : tr('setup.off'), true],
    sheet(on) {
      const linked = on && plugin === 'ok'
      const heard = ofApp(seat('claude')).some(s => s.online && s.local === false && !s.id.startsWith('ventana-'))
      return [
        ability(tr('agents.see'), '', tick(on)), ability(tr('agents.write'), '', tick(linked)), ability(tr('agents.new'), '', tick(on)),
        ability(tr('agents.ask'), tr('agents.askClaude'), tick(linked)), ability(tr('agents.plan'), '', tick(on)),
        el('p', 'hint', !on ? tr('setup.claude') : !linked ? tr(plugin === 'old' ? 'empty.old' : 'empty.plugin')
          : heard ? tr('agents.cloud') : tr(onlyTerminal() ? 'setup.connectedTerminal' : 'setup.connected')),
        ...(on && !linked ? [button(plugin === 'old' ? tr('setup.update') : tr('setup.connect'), 'wide', () => connect(true))] : []),
      ]
    },
  },
  chatgpt: {
    state: () => gpt.hooks === 'review' ? [tr('agents.step'), true] : [abilities(gpt.hooks === 'ok' ? ['write', 'ask'] : ['write'])],
    sheet(on) {
      const { hooks, plan } = gpt, asks = hooks === 'ok' || hooks === 'review', here = on && hooks !== 'none'
      const more = (key, title, note, yes, app) => here ? option(key, title, note, yes, () => connect(!yes, app)) : ability(title, note, on ? later() : tick(false))
      return [
        ability(tr('agents.see'), '', tick(on)), ability(tr('agents.write'), '', tick(on)), ability(tr('agents.new'), '', tick(on)),
        more('chatgpt-ask', tr('agents.ask'), here && hooks === 'old' ? tr('connection.old') : tr('agents.askCodex'), asks, 'chatgpt'),
        ...(here && hooks === 'review' ? [el('p', 'hint step', tr('connection.hooks'))] : []),
        more('chatgpt-plan', tr('agents.plan'), here && plan ? tr('connection.planOn') : tr('agents.planSetting'), plan, 'chatgpt-plan'),
        ...(on ? [] : [el('p', 'hint', tr('agents.reads'))]),
      ]
    },
  },
}

const houseRows = () => APPS.filter(one => one.own).flatMap(({ id, name, color, on }) => {
  const [words, alert] = on ? HOUSE[id].state() : [isFound(id) ? tr('agents.off') : tr('setup.notFound')]
  return folder(id, coloured(icon(id), color), name, words, { on, flip: yes => followAgent(id, yes), busy: turning === id, alert }, () => HOUSE[id].sheet(on))
})

/* The ones a plugin brings. They are turned on from their entry in Plugins, which is where you can see what
   they run. */
const guestRows = () => addons.all.filter(x => x.agent).flatMap(x => {
  const can = x.can ?? [], [look, health] = healthOf(x), ok = x.state === 'on', words = tr('agents.guest', { what: ok ? abilities(can) : health })
  const right = what => can.includes(what) ? tick(ok) : later()
  return folder(x.id, pluginIcon(x), x.name, words, { on: x.on, flip: on => on ? showPlugin(x.id) : askAddons('off', x.id), busy: pluginBusy === x.id, alert: look === 'wait' }, () => [
    ability(tr('agents.see'), '', tick(ok)), ability(tr('agents.write'), '', right('write')), ability(tr('agents.new'), '', right('new')), ability(tr('agents.ask'), '', right('ask')),
    button(tr('plugins.view'), 'link', () => showPlugin(x.id)),
  ])
})

const houseData = () => [APPS.map(one => one.own && one.on), plugin, gpt, devices, terminal, turning, pluginError, ofApp(seat('claude')).map(s => [s.online, s.local])]
SECTIONS.agents = {
  open() { detectApps(); lookForPlugins() },
  data: () => [houseData(), addons.all, pluginBusy, addonError],
  draw: () => [
    ...houseRows(), ...guestRows(),
    ...wrong(pluginError || addonError),
    el('p', 'hint', tr('agents.hint')),
    button(tr('agents.add'), 'wide quiet', () => openSettings('plugins', '', 'store')),
  ],
}

/* ---------- Look ---------- */

SECTIONS.look = {
  open: () => lookForPlugins(),
  data: () => [addons.all.map(x => [x.id, x.skins, x.backdrop && [x.on, x.state, x.changed]]), Backdrop.refused(), addons.chosen, !!addons.skin, addonError, preferences.width, preferences.shortTitles, fixedPosition],
  draw: () => [
    ...skinChoices(), ...notPainting(), ...wrong(addonError),
    option('shortTitles', tr('look.short'), tr('look.shortHint'), preferences.shortTitles, () => { preferences.shortTitles = !preferences.shortTitles; saveView() }),
    el('h3', '', tr('setup.size')), sizeChoices(),
    el('p', 'hint', fixedPosition ? tr('options.fixed') : tr('options.resize')),
  ],
}

/* ---------- General ---------- */

SECTIONS.general = {
  open: () => syncOptions(),
  data: () => [desktopOptions, settingError],
  draw: () => [...languageChoices(), ...optionToggles(), item(tr('options.again'), '', false, startSetup), ...wrong(settingError)],
}
