'use strict'
/* Steerbar · los plugins
   Lo que se le añade a Steerbar sin tocar Steerbar: agentes, apariencias y programas que escuchan.
   Aquí se ven, se encienden y se apagan. Quien los abre y los vigila es el núcleo. */

const NOTHING = { agents: [], all: [], skin: null, chosen: '' }
let addons = NOTHING, pluginShown = '', pluginBusy = '', addonError = ''
const pluginOf = id => addons.all.find(x => x.id === id)

function setAddons(news) {
  addons = news ?? NOTHING
  setAgents(addons.agents)
  skin = addons.skin
}

async function askAddons(action, id = '') {
  if (action !== 'list') { pluginBusy = id; addonError = ''; refresh() }
  const r = await api('/ui/addons', { action, id })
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
  if (x && !x.on) return [name + ' está apagado', 'Enciéndelo para volver a ver aquí lo que hace.', 'Ver el plugin', 'plugin']
  if (x?.state === 'opening') return ['Abriendo ' + name + '…', '', 'loading']
  if (x?.problem) return [name + ' no está funcionando', x.problem, 'Ver el plugin', 'plugin']
  if (may(a, 'new')) return ['Todavía no hay ninguna conversación', `Empieza una aquí mismo. Las que tengas en ${name} saldrán solas.`, 'Empezar una', NEW]
  return ['Todavía no hay ninguna conversación', `Cuando ${name} trabaje en este ordenador, aparecerá aquí.`]
}

/* ---------- La lista ---------- */

const joined = new Intl.ListFormat('es', { type: 'conjunction' })
const several = (n, one, many) => n === 1 ? one : n + ' ' + many
const looks = x => several(x.skins.length, 'una apariencia', 'apariencias')

/* Cómo está: la marca y lo que dice */
function healthOf(x) {
  if (x.state === 'wrong') return ['wait', 'No se puede usar']
  if (x.changed) return ['wait', 'Ha cambiado desde que lo encendiste']
  if (x.state === 'broken') return ['wait', 'No funciona']
  if (x.state === 'again') return ['wait', 'Se ha cerrado. Lo estoy abriendo otra vez']
  if (x.state === 'opening') return ['busy', 'Abriéndose']
  if (x.state === 'on') return ['done', 'Encendido']
  return ['', x.run ? 'Apagado' : 'Trae ' + looks(x)]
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
  title: () => 'Plugins',
  open: lookForPlugins,
  data: () => [addons.all, addonError],
  draw: () => [
    ...addons.all.map(x => {
      const [look, words] = healthOf(x)
      return entry(pluginIcon(x), x.name, look && mark(look), words, () => showPlugin(x.id))
    }),
    el('p', 'hint', (addons.all.length ? '' : 'Todavía no hay ninguno. ') + 'Un plugin añade un agente, una apariencia u otra cosa a Steerbar. Para poner uno, copia su carpeta en la de los plugins y saldrá aquí.'),
    button('Abrir la carpeta de los plugins', 'wide quiet', () => askAddons('folder')),
    ...(addonError ? [el('p', 'hint error', addonError)] : []),
  ],
}

/* ---------- Uno ---------- */

/* Antes de encenderlo se ve qué abre y qué podrá hacer */
panels.plugin = {
  title: () => pluginOf(pluginShown)?.name ?? 'Plugins',
  open: lookForPlugins,
  data: () => [pluginOf(pluginShown), pluginBusy, addonError],
  draw() {
    const x = pluginOf(pluginShown), back = button('Todos los plugins', 'link', () => openPanel('plugins'))
    if (!x) return [el('p', 'muted', 'Ese plugin ya no está en su carpeta.'), back]
    const rows = [], busy = pluginBusy === x.id
    const act = (text, look, action) => { const b = button(busy ? 'Un momento…' : text, look, () => askAddons(action, x.id)); b.disabled = busy; return b }
    if (x.description) rows.push(el('p', 'tells', x.description))
    if (x.state === 'wrong') return [...rows, el('p', 'hint error', x.problem), el('p', 'hint', 'Cuando se arregle en su carpeta, saldrá bien aquí.'), back]

    const can = { write: 'escribirle', new: 'empezar conversaciones', ask: 'contestar a sus permisos' }, all = (x.can ?? []).map(what => can[what])
    if (x.agent) rows.push(line('Añade a ' + x.name + ' a la barra', all.length ? 'Además de verlo, podrás ' + joined.format(all) + '.' : 'Solo para mirar: desde aquí no se le puede escribir.'))
    if (x.listens) rows.push(line('Ve lo que hacen tus otros agentes', 'Los mensajes, los comandos y los permisos de todos.'))
    if (x.skins.length) rows.push(item('Trae ' + looks(x), 'Son colores, letra y tamaños: no ejecutan nada. Pulsa para verlas.', false, () => openPanel('skins')))
    if (x.run) rows.push(line('Abre un programa en tu ordenador', 'Podrá hacer lo mismo que tú. Enciéndelo solo si te fías de quien lo hace.'), el('div', 'cmd', x.run))
    if (x.problem) rows.push(el('p', 'hint error', x.problem))
    if (x.changed) rows.push(el('p', 'hint', 'Su carpeta ha cambiado desde que lo encendiste. Si lo has actualizado tú, dalo por bueno.'), act('Dar por bueno el cambio', 'wide', 'on'))
    else if (x.state === 'broken') rows.push(act('Volver a abrirlo', 'wide', 'on'))
    if (x.run) rows.push(x.on ? act('Apagar', 'wide quiet', 'off') : act('Encender', 'wide', 'on'))
    if (addonError) rows.push(el('p', 'hint error', addonError))
    const who = [x.author && 'De ' + x.author, x.version && 'versión ' + x.version, x.homepage.replace(/^https:\/\//, '')].filter(Boolean).join(' · ')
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
const HOUSE = [
  ['', 'Oscura', 'Negra, con el color de cada agente', ['#090909', '#1c1c1c', '#ffad83', '#ececec']],
  ['steerbar/clara', 'Clara', 'Blanca, con el color de cada agente', ['#ffffff', '#e6e6ea', '#b4532a', '#1d1d21']],
]
const skinNow = () => addons.skin ? addons.chosen : ''
const skinName = () => HOUSE.find(([id]) => id === skinNow())?.[1] ?? pluginOf(addons.skin.plugin)?.skins.find(s => s.id === addons.skin.id)?.name ?? ''
/* Las de casa y, después, las de los plugins */
const skinChoices = () => [...HOUSE, ...addons.all.flatMap(x => x.skins.map(s => [x.id + '/' + s.id, s.name, s.description, s.sample]))]
  .map(([id, name, note, sample]) => entry(swatch(sample), name, skinNow() === id && icon('check'), note, () => askAddons('skin', id), 'full'))

panels.skins = {
  title: () => 'Apariencia',
  open: lookForPlugins,
  data: () => [addons.all.map(x => [x.id, x.skins]), addons.chosen, !!addons.skin, addonError],
  draw() {
    return [
      ...skinChoices(),
      el('p', 'hint', 'Llegan más con los plugins. Solo cambian colores, letra y tamaños.'),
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
      entry(wrong ? mark('wait') : icon('plugin'), 'Plugins', null, wrong ? 'Hay alguno que mirar' : on ? several(on, 'Uno encendido', 'encendidos') : 'Otros agentes y más cosas', () => openPanel('plugins')),
      entry(icon('skin'), 'Apariencia', null, skinName(), () => openPanel('skins')),
    ]
  },
})
