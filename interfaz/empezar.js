'use strict'
/* Steerbar · los primeros pasos
   Lo que hace falta la primera vez, de uno en uno y con las piezas de siempre. Salen solos hasta que
   se terminan o se saltan, y se repiten desde Opciones. */

let firstStep = 0

const STEPS = [
  {
    data: () => [plugin, devices?.claude],
    draw() {
      const ok = plugin === 'ok'
      const text = ok ? 'Conectado. Abre una conversación nueva en la pestaña Code de Claude y saldrá aquí. Las que ya estaban abiertas salen cuando las cierras y las vuelves a abrir.'
        : devices && !devices.claude ? 'No encuentro la app de Claude. Si usas Claude Code en la terminal, conéctalo igual. Si no, sigue: esto se queda en ＋.'
          : 'Steerbar copia un plugin en tu carpeta de Claude Code para ver qué hace y pasarle lo que le escribas. No cambia nada más.'
      return [
        entry(mark(ok ? 'done' : ''), 'Claude Code', null, ok ? 'Conectado' : 'Sin conectar'),
        el('p', 'hint', text),
        ...(ok ? [] : [button(plugin === 'old' ? 'Actualizar la conexión' : 'Conectar Claude', 'wide', () => connect(true))]),
        el('p', 'hint', 'Su chat normal, los proyectos y las sesiones en la nube salen solos cuando abres su ventana.'),
      ]
    },
  },
  {
    data: () => gpt,
    draw: () => [
      entry(mark(gpt.hooks === 'none' ? '' : 'done'), 'ChatGPT y Codex', null, gpt.hooks === 'none' ? 'No lo encuentro en este ordenador' : 'Listo: no hay nada que conectar'),
      el('p', 'hint', gpt.hooks === 'none' ? 'Si lo instalas, sus conversaciones saldrán solas.' : 'Sus conversaciones salen solas. Lo de aquí abajo es por si quieres más.'),
      ...(gpt.hooks === 'none' ? [] : chatgptChoices()),
    ],
  },
  {
    data: () => [addons.chosen, !!addons.skin, addons.all.map(x => x.skins), preferences.width, addonError],
    draw: () => [
      el('p', 'what', 'Cómo se ve'),
      ...skinChoices(),
      el('h3', '', 'Tamaño'),
      sizeChoices(),
      ...(addonError ? [el('p', 'hint error', addonError)] : []),
    ],
  },
  {
    data: () => [desktopOptions, preferences.idle],
    draw: () => [
      el('p', 'what', 'Cómo la usas'),
      ...optionToggles(),
      el('p', 'hint', 'Para mirar si hay una versión nueva se conecta a GitHub, sin mandar nada tuyo. Solo se instala si la firma quien hace Steerbar.'),
      el('h3', '', 'Botón rápido para crear'),
      el('div', 'muted', 'Sale en la cara cuando no hay nada en marcha.'),
      restChoices(),
      el('p', 'hint', 'La tarjeta se recoge en una cara: pasa el ratón por ella para abrirla. Todo esto se cambia en ＋ › Opciones.'),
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
  title: () => 'Primeros pasos · ' + (firstStep + 1) + ' de ' + STEPS.length,
  open: () => syncOptions(),
  data: () => [firstStep, pluginError, settingError, STEPS[firstStep].data()],
  draw() {
    const last = firstStep === STEPS.length - 1, problem = pluginError || settingError
    const steps = el('div', 'result-actions')
    if (firstStep) steps.append(button('Atrás', 'link quiet', () => turnTo(firstStep - 1)))
    else steps.append(button('Saltar', 'link quiet', endSetup))
    steps.append(button(last ? 'Empezar' : 'Siguiente', 'link', () => (last ? endSetup() : turnTo(firstStep + 1))))
    return [...STEPS[firstStep].draw(), ...(problem ? [el('p', 'hint error', problem)] : []), steps]
  },
}
