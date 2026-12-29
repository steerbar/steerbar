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
  if (inSettings('voice')) openPanel('')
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
  if (!inSettings('voice')) openSettings('voice')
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

async function changed({ state: now, models = talk.models, model = talk.model, language = talk.language, size = 0, done = 0, unpacking = false, error }) {
  await 0   // en el saludo, hud.js todavía no ha apuntado si hay ventana
  if (now !== talk.state) talk.error = ''
  Object.assign(talk, { state: now, models, model, language, size, done, unpacking })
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

$('dictate').onclick = () => talk.ending ? cancel() : talk.on ? finish() : talk.state === 'ready' ? speak(true) : openSettings('voice')
$('dictate').oncontextmenu = e => { e.preventDefault(); if (!talk.on) openSettings('voice') }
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

/* ---------- Which language ----------
   The core says what there is (voice/install.rs). You choose a language and not a model: each one has its own,
   and several share the same one, so switching between them downloads nothing. Separately, there is the one
   that detects them by itself, which is much larger. */

const models = () => talk.models ?? []
const light = () => models().filter(m => !m.any)
const modelOf = code => light().find(m => m.languages.includes(code))
const using = () => models().find(m => m.id === talk.model)
const capital = name => name[0].toLocaleUpperCase(locale) + name.slice(1)
/* The ones the browser can't name */
const UNNAMED = { ba: 'voice.bashkir', 'ku-Sorani': 'voice.sorani' }
const language = code => UNNAMED[code] ? tr(UNNAMED[code]) : new Intl.DisplayNames(locale, { type: 'language' }).of(code)
const languageOf = code => capital(language(code))
const manyOf = m => tr('voice.many', { count: m.languages.length })

/* The computer's own, as dictation calls it: it tells scripts apart, but not countries */
function known(tag) {
  const { language, script } = new Intl.Locale(tag).maximize()
  return [`${language}-${script}`, { nb: 'no', nn: 'no', ckb: 'ku-Sorani' }[language] ?? language].find(modelOf)
}
const mine = () => navigator.languages.map(known).find(Boolean)

/* The one offered for download: the one you clicked or, otherwise, the computer's */
let spoken = ''
const offered = () => spoken || mine() || 'en'

/* Close at hand, the usual ones; the rest, in the list */
function languageButtons(now, codes, pick) {
  const box = el('div', 'session-tools languages')
  box.setAttribute('role', 'group')
  box.ariaLabel = tr('voice.language')
  for (const code of new Set([now, ...codes])) {
    const b = button(languageOf(code), 'link', () => pick(code))
    b.ariaPressed = String(code === now)
    box.append(b)
  }
  box.append(button(tr('voice.other'), 'link', () => openSettings('voice', '', 'languages')))
  return box
}

/* ---------- Its section in settings ---------- */

const megas = bytes => number.format(Math.round(bytes / 1e6))
const inWords = codes => new Intl.ListFormat(locale).format(codes.map(language).sort((a, b) => a.localeCompare(b, locale)))
const ask = (wish, more) => voice(wish, more).then(r => { if (!r.ok) failed(r.reason) })
const speakIn = (m, code) => ask('use', { model: m.id, language: code })
function install(m, code) {
  ask('install', { model: m.id, language: code })
  if (setting.page) openSettings('voice')
}
const problem = () => talk.error ? [el('p', 'hint error', explain(talk.error))] : []

const say = (sign, title, note) => entry(sign, title, null, note)
SECTIONS.voice = {
  data: () => [talk.state, talk.models, talk.model, talk.language, talk.done, talk.unpacking, talk.error, talk.key, talk.taken, spoken],
  draw() {
    if (setting.page === 'languages') return voiceLanguages()
    const rows = problem(), now = using()
    if (talk.state === 'installing') {
      const meter = el('div', 'meter'), track = el('div', 'track'), fill = el('i')
      fill.style.width = talk.done * 100 + '%'
      track.append(fill)
      meter.append(el('div', '', talk.unpacking ? tr('voice.preparing') : tr('voice.downloading', { done: megas(talk.done * talk.size), total: megas(talk.size) })), track)
      rows.push(meter, el('p', 'hint', tr('voice.resume')), button(tr('voice.pause'), 'wide quiet', () => voice('pause')))
    } else if (now) {
      if (talk.key) rows.push(say(mark('busy'), tr('voice.hold', { key: talk.key }), tr('voice.release')))
      else if (talk.taken) rows.push(say(null, tr('voice.noKey'), talk.taken))
      rows.push(say(icon('mic'), talk.key ? tr('voice.orMic') : tr('voice.mic'), tr('voice.silence')))
      const ready = [mine(), 'es', 'en'].filter(code => code && modelOf(code)?.ready)
      if (now.any) rows.push(item(tr('voice.language'), manyOf(now), false, () => openSettings('voice', '', 'languages')))
      else rows.push(el('h3', '', tr('voice.language')), languageButtons(talk.language, ready, code => speakIn(modelOf(code), code)))
      rows.push(el('p', 'hint', tr(now.any ? 'voice.creditAny' : 'voice.credit', now)))
    } else if (models().length) {
      const code = offered(), m = modelOf(code), others = m.languages.filter(l => l !== code)
      rows.push(
        el('p', 'hint', tr('voice.info')),
        el('h3', '', tr('voice.language')), languageButtons(code, [mine(), 'es', 'en'].filter(Boolean), code => { spoken = code; refresh() }),
        ...(mine() ? [] : [el('p', 'hint error', tr('voice.unknown', { language: language(new Intl.Locale(navigator.languages[0]).language) }))]),
        button(tr('voice.download', { size: megas(m.size) }), 'wide', () => install(m, code)),
        el('p', 'hint', [tr('voice.disk', { disk: megas(m.disk) }), others.length ? tr('voice.also', { languages: inWords(others) }) : ''].join(' ')),
        button(tr('voice.useWindows'), 'wide quiet', () => { input.focus(); window_('dictate') }))
    } else rows.push(el('p', 'hint', tr('voice.windows')))      // in a browser, without the app
    return rows
  },
}

/* All the languages: one click switches to one that is already there or downloads the missing one */
function voiceLanguages() {
  const busy = talk.state === 'installing' || talk.state === 'listening', rows = problem()
  const row = (m, code, title) => {
    const on = m.id === talk.model && (m.any || code === talk.language)
    const state = on ? tr('voice.using') : m.ready ? tr('voice.use') : tr('voice.size', { size: megas(m.size) })
    return entry(mark(on ? 'done' : ''), title, el('span', '', state), '', busy || on ? null : () => m.ready ? speakIn(m, code) : install(m, code))
  }
  const drop = (m, name) => button(tr('voice.remove', { name, disk: megas(m.disk) }), 'link', () => ask('remove', { model: m.id }))
  const sorted = list => list.flatMap(m => m.languages.map(code => [m, code, languageOf(code)])).sort((a, b) => a[2].localeCompare(b[2], locale))
  for (const m of light().filter(m => m.ready)) {
    rows.push(...sorted([m]).map(r => row(...r)))
    if (!busy) rows.push(drop(m, inWords(m.languages)))
  }
  for (const m of models().filter(m => m.any)) {
    rows.push(el('h3', '', tr('voice.heavy')), row(m, m.languages[0], manyOf(m)), el('p', 'hint', tr('voice.knows', { languages: inWords(m.languages) })))
    if (m.ready && !busy) rows.push(drop(m, manyOf(m)))
  }
  return [goBack(), ...rows, el('h3', '', tr('voice.all')), ...sorted(light().filter(m => !m.ready)).map(r => row(...r))]
}
