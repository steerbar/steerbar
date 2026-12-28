'use strict'
/* Steerbar · dictado
   La voz se pasa a texto en este ordenador, sin internet. El texto cae en el cuadro de siempre,
   así que se manda, se corrige o contesta a un aviso igual que si lo hubieras escrito. */

/* Palabras que hablando con un agente salen mucho y que, sin avisar, el modelo no reconocería */
const WORDS = ['Claude', 'ChatGPT', 'Steerbar', 'GitHub', 'commit', 'pull request', 'widget', 'plugin', 'Python', 'Rust', 'JavaScript', 'TypeScript', 'frontend', 'backend', 'prompt', 'token', 'Ollama']
const TAP = 350              // ms: por debajo es un toque; por encima, hablar con la tecla pulsada
const QUIET = 5000           // ms sin decir nada, con las manos libres, para darlo por terminado
const KEEP = 20000           // ms que sigue a la vista lo dictado mientras no lo mandes

/* Las órdenes, de una en una: «para» no puede llegar antes que «empieza» */
let wishes = Promise.resolve()
const voice = (wish, more) => wishes = wishes.then(() => api('/ui/voice', { do: wish, ...more }))

const press = { at: 0, sends: false }
let keep = 0

/* Lo que se dicta responde al aviso que había al empezar a hablar, no al que llegue entretanto */
async function speak(hands) {
  const s = shown(app)
  if (!s?.online || talk.on || input.disabled) return
  if (!state[app].draft) aim()
  if (panel === 'dictate') openPanel('')
  Object.assign(talk, { on: true, ending: false, hands, send: false, error: '', text: '', before: input.value.trim(), app, at: Date.now() })
  show()
  const r = await voice('start', { words: [...WORDS, s.project].filter(Boolean) })
  if (!r.ok) failed(r.reason)
}

function finish() {
  if (!talk.on || talk.ending) return
  talk.ending = true
  voice('stop')
  show()
}

function cancel() {
  if (!talk.on) return
  Object.assign(talk, { on: false, ending: false })
  voice('cancel')
  write('')
  show()
}

function failed(reason) {
  Object.assign(talk, { on: false, ending: false, error: reason })
  if (panel !== 'dictate') openPanel('dictate')
  refresh()
}

/* Entra en el cuadro como si lo hubieras tecleado. Si te has cambiado de pestaña, espera en la suya. */
function write(text) {
  const all = [talk.before, text].filter(Boolean).join(' ')
  if (talk.app !== app) { state[talk.app].draft = all; return }
  if (input.value === all) return
  input.value = all
  input.dispatchEvent(new Event('input'))
  input.scrollLeft = input.scrollWidth
  input.scrollTop = input.scrollHeight
}

/* Mientras hablas, y un rato después, el cuadro de texto se queda fuera */
function show() {
  $('dictate').classList.toggle('on', talk.on)
  if (!talk.on) $('dictate').style.removeProperty('--level')
  clearTimeout(keep)
  hover(true)
  if (!talk.on) keep = setTimeout(() => hover(stage.matches(':hover')), KEEP)
  refresh()
}

function heard(m) {
  if (!talk.on) return
  if (m.text !== talk.text) talk.at = Date.now()
  talk.text = m.text
  write(m.text)
  if (!m.final) return
  Object.assign(talk, { on: false, ending: false, text: '' })
  show()
  if (talk.send && talk.app === app) $('chat').requestSubmit()
}

document.addEventListener('news', ({ detail: m }) => {
  if (m.type === 'heard') heard(m)
  else if (m.type === 'level') {
    if (!talk.on) return
    hover(true)
    $('dictate').style.setProperty('--level', m.level)
    if (talk.hands && talk.text && Date.now() - talk.at > QUIET) finish()
  } else if (m.type === 'voice') changed(m)
  else if (m.type === 'hello' && m.voice) changed(m.voice)
})

async function changed({ state: now, size, done = 0, unpacking = false, error }) {
  await 0   // en el saludo, hud.js todavía no ha apuntado si hay ventana
  if (now !== talk.state) talk.error = ''
  Object.assign(talk, { state: now, size, done, unpacking })
  if (error) failed(error)
  else if (now !== 'listening') Object.assign(talk, { on: false, ending: false })
  $('dictate').classList.toggle('on', talk.on)
  refresh()
  // La tecla solo se le pide a Windows si sirve para algo
  if (!shell || now === 'installing' || now === 'listening') return
  const { key = '', reason = '' } = await api('/ui/shell', { action: 'key', on: now === 'ready' })
  Object.assign(talk, { key, taken: reason })
  refresh()
}

/* ---------- La tecla ----------
   Mantenerla es hablar: al soltarla termina. Un toque manda lo que haya dictado o, si no hay nada,
   empieza con las manos libres; otro toque termina. */

function down() {
  Object.assign(press, { at: 0, sends: !talk.on && !!input.value.trim() })
  if (talk.on) return finish()
  press.at = performance.now()
  wake()
  speak(false)
}
function up() {
  if (!press.at) return
  const tap = performance.now() - press.at < TAP
  press.at = 0
  if (!tap) return finish()
  if (!press.sends) { talk.hands = true; return }
  cancel()
  $('chat').requestSubmit()
}
document.addEventListener('talk', e => e.detail ? down() : up())

/* ---------- Con el ratón y el teclado ---------- */

$('dictate').onclick = () => talk.ending ? cancel() : talk.on ? finish() : talk.state === 'ready' ? speak(true) : openPanel('dictate')
/* Enter mientras hablas: termina la frase y la manda */
stage.addEventListener('submit', e => {
  if (!talk.on) return
  e.preventDefault()
  e.stopPropagation()
  talk.send = true
  finish()
}, true)
input.addEventListener('keydown', e => { if (e.key === 'Escape') cancel() })
/* Si te pones a escribir, manda lo que escribes */
input.addEventListener('input', e => { if (e.isTrusted && talk.on) { Object.assign(talk, { on: false, ending: false }); voice('cancel'); show() } })

/* ---------- Panel ---------- */

const megas = bytes => number.format(Math.round(bytes / 1e6))

const say = (sign, title, note) => entry(sign, title, null, note)
panels.dictate = {
  title: () => tr('voice.title'),
  data: () => [talk.state, talk.done, talk.unpacking, talk.error, talk.key, talk.taken],
  draw() {
    const rows = talk.error ? [el('p', 'hint error', explain(talk.error))] : []
    if (talk.state === 'installing') {
      const meter = el('div', 'meter'), track = el('div', 'track'), fill = el('i')
      fill.style.width = talk.done * 100 + '%'
      track.append(fill)
      meter.append(el('div', '', talk.unpacking ? tr('voice.preparing') : tr('voice.downloading', { done: megas(talk.done * talk.size), total: megas(talk.size) })), track)
      rows.push(meter, el('p', 'hint', tr('voice.resume')), button(tr('voice.pause'), 'wide quiet', () => voice('pause')))
    } else if (talk.state === 'missing') {
      rows.push(
        el('p', 'hint', tr('voice.info', { size: megas(talk.size) })),
        button(tr('voice.download'), 'wide', () => voice('install')),
        button(tr('voice.useWindows'), 'wide quiet', () => { input.focus(); window_('dictate') }))
    } else {
      if (talk.key) rows.push(say(mark('busy'), tr('voice.hold', { key: talk.key }), tr('voice.release')))
      else if (talk.taken) rows.push(say(null, tr('voice.noKey'), talk.taken))
      rows.push(
        say(icon('mic'), talk.key ? tr('voice.orMic') : tr('voice.mic'), tr('voice.silence')),
        button(tr('voice.remove'), 'wide quiet', () => voice('remove')),
        el('p', 'hint', tr('voice.credit')))
    }
    return rows
  },
}

/* También se llega desde ＋, que es donde se añaden cosas */
offers.push({
  data: () => talk.state,
  draw() {
    const ready = talk.state === 'ready' || talk.state === 'listening'
    return [entry(mark(ready ? 'done' : ''), tr('voice.title'), null, ready ? tr('voice.ready') : talk.state === 'installing' ? tr('voice.busy') : tr('voice.missing'), () => openPanel('dictate'))]
  },
})
