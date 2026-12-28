'use strict'
/* Steerbar · idiomas. Solo se buscan claves de Steerbar. Los valores que vienen de fuera
   se insertan una vez, como texto, sin interpretar llaves ni etiquetas. */

function browserLanguage() {
  for (let tag of navigator.languages) {
    while (tag) {
      const match = Object.keys(catalogs).find(code => code.toLowerCase() === tag.toLowerCase())
      if (match) return match
      const end = tag.lastIndexOf('-')
      if (end < 0) break
      tag = tag.slice(0, end)
    }
  }
  return 'en'
}
const validLanguage = id => typeof id === 'string' && Object.hasOwn(catalogs, id) ? id : 'auto'
let systemLanguage = browserLanguage()
let locale, number, short, when, joined, plurals

function tr(id, values = {}) {
  const messages = catalogs[locale].messages
  const phrase = Object.hasOwn(messages, id) && messages[id] || catalogs.en.messages[id]
  if (!phrase) return id
  const text = typeof phrase === 'string' ? phrase : phrase[plurals.select(values.count)] ?? phrase.other
  if (!text.includes('{')) return text
  return text.replace(/\{(\w+)\}/g, (_, key) => {
    const value = values[key]
    return typeof value === 'number' ? number.format(value) : value ?? ''
  })
}

function applyLanguage(choice) {
  locale = validLanguage(choice) === 'auto' ? systemLanguage : choice
  if (!Object.hasOwn(catalogs, locale)) locale = 'en'
  document.documentElement.lang = locale
  number = new Intl.NumberFormat(locale, { useGrouping: 'always', maximumFractionDigits: 0 })
  short = new Intl.NumberFormat(locale, { notation: 'compact', maximumSignificantDigits: 3 })
  when = new Intl.DateTimeFormat(locale, { weekday: 'long', hour: '2-digit', minute: '2-digit' })
  joined = new Intl.ListFormat(locale, { type: 'conjunction' })
  plurals = new Intl.PluralRules(locale)
  for (const e of document.querySelectorAll('[data-label]')) e.title = e.ariaLabel = tr(e.dataset.label)
  for (const e of document.querySelectorAll('[data-aria]')) e.ariaLabel = tr(e.dataset.aria)
  for (const e of document.querySelectorAll('[data-title]')) e.title = tr(e.dataset.title)
  for (const e of document.querySelectorAll('[data-text]')) e.textContent = tr(e.dataset.text)
}

// La muestra y el núcleo sin ventana se usan también en la web y en las pruebas en español.
applyLanguage('es')

// Las versiones actuales del núcleo mandan el motivo en español. Se reconocen solo
// sus errores, sin cambiar el protocolo ni buscar coincidencias en las conversaciones.
const reasons = new Map(), detailedReasons = []
for (const [id, source] of Object.entries(catalogs.es.messages)) {
  if (!id.startsWith('error.')) continue
  if (source.includes('{app}')) {
    for (const app of ['ChatGPT', 'Claude']) reasons.set(source.replace('{app}', app), { id, app })
  } else if (source.includes('{detail}')) {
    const [start, end] = source.split('{detail}')
    detailedReasons.push({ id, start, end })
  } else reasons.set(source, { id })
}

function explain(reason) {
  if (locale === 'es' || !reason || typeof reason !== 'string') return reason
  const known = reasons.get(reason)
  if (known) return tr(known.id, known)
  for (const { id, start, end } of detailedReasons) {
    if (!reason.startsWith(start) || !reason.endsWith(end)) continue
    const detail = reason.slice(start.length, reason.length - end.length)
    return tr(id, { detail: explain(detail) })      // un motivo puede llevar otro dentro
  }
  return reason
}
