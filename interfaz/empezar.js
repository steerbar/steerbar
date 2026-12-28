'use strict'
/* Steerbar · los primeros pasos
   Lo que hace falta la primera vez, de uno en uno y con las piezas de siempre. Salen solos hasta que
   se terminan o se saltan, y se repiten desde Opciones. */

let firstStep = 0

const STEPS = [
  {
    data: () => [plugin, devices?.claude, terminal],
    draw() {
      const ok = plugin === 'ok'
      const text = ok ? tr(onlyTerminal() ? 'setup.connectedTerminal' : 'setup.connected')
        : devices && !devices.claude && !terminal ? tr('setup.noClaude')
          : tr('setup.claude')
      return [
        ...languageChoices(),
        entry(mark(ok ? 'done' : ''), 'Claude Code', null, ok ? tr('setup.ready') : tr('setup.off')),
        el('p', 'hint', text),
        ...(ok ? [] : [button(plugin === 'old' ? tr('setup.update') : tr('setup.connect'), 'wide', () => connect(true))]),
        el('p', 'hint', tr('setup.cloud')),
      ]
    },
  },
  {
    data: () => gpt,
    draw: () => [
      entry(mark(gpt.hooks === 'none' ? '' : 'done'), tr('setup.chat'), null, gpt.hooks === 'none' ? tr('setup.notFound') : tr('setup.builtIn')),
      el('p', 'hint', gpt.hooks === 'none' ? tr('setup.install') : tr('setup.more')),
      ...(gpt.hooks === 'none' ? [] : chatgptChoices()),
    ],
  },
  {
    data: () => [addons.chosen, !!addons.skin, addons.all.map(x => x.skins), preferences.width, addonError],
    draw: () => [
      el('p', 'what', tr('setup.look')),
      ...skinChoices(),
      el('h3', '', tr('setup.size')),
      sizeChoices(),
      ...(addonError ? [el('p', 'hint error', addonError)] : []),
    ],
  },
  {
    data: () => [desktopOptions, preferences.idle],
    draw: () => [
      el('p', 'what', tr('setup.use')),
      ...optionToggles(),
      el('p', 'hint', tr('setup.github')),
      el('h3', '', tr('setup.create')),
      el('div', 'muted', tr('setup.quick')),
      restChoices(),
      el('p', 'hint', tr('setup.face')),
    ],
  },
]

function startSetup() {
  firstStep = 0
  kept = opened = true
  if (panel !== 'setup') openPanel('setup')
}
function endSetup() {
  preferences.welcomed = true
  saveView()
  openPanel('')
}
function turnTo(step) {
  firstStep = step
  scroll.scrollTop = 0
  refresh()
}

panels.setup = {
  title: () => tr('setup.step', { step: firstStep + 1, total: STEPS.length }),
  open: () => syncOptions(),
  data: () => [firstStep, pluginError, settingError, STEPS[firstStep].data()],
  draw() {
    const last = firstStep === STEPS.length - 1, problem = pluginError || settingError
    const steps = el('div', 'result-actions')
    if (firstStep) steps.append(button(tr('common.back'), 'link quiet', () => turnTo(firstStep - 1)))
    else steps.append(button(tr('setup.skip'), 'link quiet', endSetup))
    steps.append(button(last ? tr('setup.start') : tr('common.next'), 'link', () => (last ? endSetup() : turnTo(firstStep + 1))))
    return [...STEPS[firstStep].draw(), ...(problem ? [el('p', 'hint error', problem)] : []), steps]
  },
}
