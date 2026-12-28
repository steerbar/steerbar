'use strict'
/* Steerbar · los plugins
   Lo que se le añade a Steerbar sin tocar Steerbar: agentes, apariencias y programas que escuchan.
   Aquí se ven, se encienden y se apagan. Quien los abre y los vigila es el núcleo. */

const NOTHING = { agents: [], all: [], skin: null, chosen: '' }
let addons = NOTHING, pluginShown = '', pluginBusy = '', addonError = ''
const pluginOf = id => addons.all.find(x => x.id === id)
/* El nombre o la descripción de un plugin o de una apariencia, en el idioma de la tarjeta si quien lo ha hecho los ha
   traducido. En la barra, un agente se llama siempre igual. */
const textOf = (x, what) => (x.translations?.[locale] ?? x.translations?.[locale.split('-')[0]])?.[what] || x[what]

function setAddons(news) {
  addons = news ?? NOTHING
  setAgents(addons.agents)
  skin = addons.skin
}

async function askAddons(action, id = '', print = undefined) {
  if (action !== 'list') { pluginBusy = id; addonError = ''; refresh() }
  const r = await api('/ui/addons', { action, id, print })
  if (action !== 'list') pluginBusy = ''
  if (r.ok) setAddons(r)
  else if (action !== 'list') addonError = r.reason
  refresh()
}
/* Quien está poniendo uno lo ve salir sin cerrar el panel */
const lookForPlugins = () => askAddons('list')
setInterval(() => { if (['plugins', 'plugin', 'skins'].includes(panel) && !pluginBusy) lookForPlugins() }, 3000)

/* ---------- Un agente de plugin sin conversaciones ---------- */

/* Título, explicación y botón, como los de `nothing` */
function idleAgent(a) {
  const { id, name } = APPS[a], x = pluginOf(id)
  if (x && !x.on) return [tr('plugins.disabled', { name }), tr('plugins.enable'), tr('plugins.view'), 'plugin']
  if (x?.state === 'opening') return [tr('plugins.opening', { name }), '', 'loading']
  if (x?.problem) return [tr('plugins.failed', { name }), explain(x.problem), tr('plugins.view'), 'plugin']
  if (may(a, 'new')) return [tr('empty.noChats'), tr('plugins.start', { name }), tr('plugins.new'), NEW]
  return [tr('empty.noChats'), tr('plugins.wait', { name })]
}

/* ---------- La lista ---------- */

const looks = x => tr('plugins.skins', { count: x.skins.length })

/* Cómo está: la marca y lo que dice */
function healthOf(x) {
  if (x.state === 'wrong') return ['wait', tr('plugins.invalid')]
  if (x.changed) return ['wait', tr('plugins.changed')]
  if (x.state === 'broken') return ['wait', tr('plugins.broken')]
  if (x.state === 'again') return ['wait', tr('plugins.retry')]
  if (x.state === 'opening') return ['busy', tr('plugins.starting')]
  if (x.state === 'on') return ['done', tr('plugins.on')]
  return ['', x.run ? tr('plugins.off') : looks(x)]
}

function pluginIcon(x) {
  if (!x.agent) return icon(x.run || !x.skins.length ? 'plugin' : 'skin')
  const s = emblem({ ...x, icon: x.agent.icon })
  s.style.color = x.agent.color || PLAIN
  return s
}
function showPlugin(id) {
  pluginShown = id
  addonError = ''
  if (panel === 'plugin') panel = ''
  openPanel('plugin')
}

panels.plugins = {
  title: () => tr('plugins.title'),
  open: lookForPlugins,
  data: () => [addons.all, addonError],
  draw: () => [
    ...addons.all.map(x => {
      const [look, words] = healthOf(x)
      return entry(pluginIcon(x), textOf(x, 'name'), look && mark(look), words, () => showPlugin(x.id))
    }),
    el('p', 'hint', (addons.all.length ? '' : tr('plugins.none')) + tr('plugins.hint')),
    button(tr('plugins.folder'), 'wide quiet', () => askAddons('folder')),
    ...(addonError ? [el('p', 'hint error', addonError)] : []),
  ],
}

/* ---------- Uno ---------- */

/* Antes de encenderlo se ve qué abre y qué podrá hacer */
panels.plugin = {
  title: () => { const x = pluginOf(pluginShown); return x ? textOf(x, 'name') : tr('plugins.title') },
  open: lookForPlugins,
  data: () => [pluginOf(pluginShown), pluginBusy, addonError],
  draw() {
    const x = pluginOf(pluginShown), back = button(tr('plugins.all'), 'link', () => openPanel('plugins'))
    if (!x) return [el('p', 'muted', tr('plugins.gone')), back]
    const rows = [], busy = pluginBusy === x.id, tells = textOf(x, 'description')
    const act = (text, look, action) => { const b = button(busy ? tr('common.wait') : text, look, () => askAddons(action, x.id, x.print)); b.disabled = busy; return b }
    if (tells) rows.push(el('p', 'tells', tells))
    if (x.state === 'wrong') return [...rows, el('p', 'hint error', explain(x.problem)), el('p', 'hint', tr('plugins.fix')), back]

    const can = { write: tr('plugins.write'), new: tr('plugins.create'), ask: tr('plugins.approve') }, all = (x.can ?? []).map(what => can[what])
    if (x.agent) rows.push(line(tr('plugins.add', { name: x.name }), all.length ? tr('plugins.can', { list: joined.format(all) }) : tr('plugins.readOnly')))
    if (x.listens) rows.push(line(tr('plugins.listens'), tr('plugins.listensHint')))
    if (x.skins.length) rows.push(item(looks(x), tr('plugins.themeHint'), false, () => openPanel('skins')))
    if (x.run) rows.push(line(tr('plugins.run'), tr('plugins.trust')), el('div', 'cmd', x.run))
    if (x.problem) rows.push(el('p', 'hint error', explain(x.problem)))
    if (x.changed) rows.push(el('p', 'hint', tr('plugins.review')), act(tr('plugins.accept'), 'wide', 'on'))
    else if (x.state === 'broken') rows.push(act(tr('plugins.reopen'), 'wide', 'on'))
    if (x.run) rows.push(x.on ? act(tr('plugins.turnOff'), 'wide quiet', 'off') : act(tr('plugins.turnOn'), 'wide', 'on'))
    if (addonError) rows.push(el('p', 'hint error', addonError))
    const who = [x.author && tr('plugins.author', { author: x.author }), x.version && tr('plugins.version', { version: x.version }), x.homepage.replace(/^https:\/\//, '')].filter(Boolean).join(' · ')
    if (who) rows.push(el('p', 'hint', who))
    return [...rows, back]
  },
}

/* ---------- Apariencia ---------- */

/* Una muestra: el fondo, las piezas, el color y la letra */
function swatch(colors) {
  const box = el('i', 'swatch')
  for (const color of colors) { const part = el('i'); part.style.background = color; box.append(part) }
  return box
}
/* Las dos que vienen con Steerbar. Una muestra son cuatro colores: papel, botones, detalles y letra */
const houseSkins = () => [
  ['', tr('theme.dark'), tr('theme.darkHint'), ['#090909', '#1c1c1c', '#ffad83', '#ececec']],
  ['steerbar/clara', tr('theme.light'), tr('theme.lightHint'), ['#ffffff', '#e6e6ea', '#b4532a', '#1d1d21']],
]
const skinNow = () => addons.skin ? addons.chosen : ''
function skinName() {
  const house = houseSkins().find(([id]) => id === skinNow())
  if (house) return house[1]
  const worn = pluginOf(addons.skin.plugin)?.skins.find(s => s.id === addons.skin.id)
  return worn ? textOf(worn, 'name') : ''
}
/* Las de casa y, después, las de los plugins */
const skinChoices = () => [...houseSkins(), ...addons.all.flatMap(x => x.skins.map(s => [x.id + '/' + s.id, textOf(s, 'name'), textOf(s, 'description'), s.sample]))]
  .map(([id, name, note, sample]) => entry(swatch(sample), name, skinNow() === id && icon('check'), note, () => askAddons('skin', id), 'full'))

panels.skins = {
  title: () => tr('options.theme'),
  open: lookForPlugins,
  data: () => [addons.all.map(x => [x.id, x.skins]), addons.chosen, !!addons.skin, addonError],
  draw() {
    return [
      ...skinChoices(),
      el('p', 'hint', tr('theme.more')),
      ...(addonError ? [el('p', 'hint error', addonError)] : []),
    ]
  },
}

/* También se llega desde ＋, que es donde se añaden cosas */
offers.push({
  data: () => [addons.all.map(x => [x.run && x.on, x.problem, x.changed]), skinName()],
  draw() {
    const on = addons.all.filter(x => x.run && x.on).length, wrong = addons.all.some(x => x.problem || x.changed)
    return [
      entry(wrong ? mark('wait') : icon('plugin'), tr('plugins.title'), null, wrong ? tr('plugins.attention') : on ? tr('plugins.active', { count: on }) : tr('plugins.more'), () => openPanel('plugins')),
      entry(icon('skin'), tr('options.theme'), null, skinName(), () => openPanel('skins')),
    ]
  },
})
