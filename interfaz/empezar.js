'use strict'
/* Steerbar · first steps
   What is needed the first time, one step at a time and with the usual building blocks. They come up by
   themselves until they are finished or skipped, and can be repeated from Settings, where nearly all of their
   pieces come from. */

let firstStep = 0

const STEPS = [
  {
    data: houseData,
    draw: () => [
      ...languageChoices(),
      el('h3', '', tr('setup.work')),
      ...houseRows(),
      el('p', 'hint', tr('setup.private')),
    ],
  },
  {
    data: () => SECTIONS.look.data(),
    draw: () => [
      el('p', 'what', tr('setup.look')),
      ...skinChoices(),
      el('h3', '', tr('setup.size')),
      sizeChoices(),
      ...wrong(addonError),
    ],
  },
  {
    data: () => desktopOptions,
    draw: () => [
      el('p', 'what', tr('setup.use')),
      el('p', 'hint', tr('setup.face')),
      ...optionToggles(),
      el('p', 'hint', tr('setup.github')),
    ],
  },
]

function startSetup() {
  firstStep = 0
  setting.sheet = ''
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
  open: () => { syncOptions(); detectApps() },
  data: () => [firstStep, setting, pluginError, settingError, STEPS[firstStep].data()],
  draw() {
    const last = firstStep === STEPS.length - 1, problem = pluginError || settingError
    const steps = el('div', 'result-actions')
    if (firstStep) steps.append(button(tr('common.back'), 'link quiet', () => turnTo(firstStep - 1)))
    else steps.append(button(tr('setup.skip'), 'link quiet', endSetup))
    steps.append(button(last ? tr('setup.start') : tr('common.next'), 'link', () => (last ? endSetup() : turnTo(firstStep + 1))))
    return [...STEPS[firstStep].draw(), ...(problem ? [el('p', 'hint error', problem)] : []), steps]
  },
}
