// Los JSON son la fuente. La tarjeta también se abre sin servidor y sin acceso a la red.
// node app/idiomas.mjs [--check]   ·   node app/idiomas.mjs --new fr Français
import fs from 'node:fs'
import { fileURLToPath } from 'node:url'
import { join } from 'node:path'
import assert from 'node:assert/strict'

const folder = fileURLToPath(new URL('./idiomas/', import.meta.url))
const output = fileURLToPath(new URL('../interfaz/catalogos.js', import.meta.url))
const read = file => JSON.parse(fs.readFileSync(join(folder, file), 'utf8'))
const template = read('en.json')
const [action, language, name] = process.argv.slice(2)
function validateCode(code) {
  assert.ok(code && code !== 'auto' && Intl.getCanonicalLocales(code)[0] === code, 'Usa un código de idioma válido, como fr o pt-BR')
}
if (action === '--new') {
  validateCode(language)
  assert.ok(name?.trim(), 'Falta el nombre del idioma')
  const file = join(folder, language + '.json')
  const categories = new Intl.PluralRules(language).resolvedOptions().pluralCategories
  const messages = { ...template.messages }
  for (const [id, base] of Object.entries(messages)) {
    if (typeof base !== 'string') messages[id] = Object.fromEntries(categories.map(form => [form, base[form] ?? base.other]))
  }
  fs.writeFileSync(file, JSON.stringify({ name, messages }, null, 2) + '\n', { flag: 'wx' })
  console.log('Traduce los valores de ' + file + ' y ejecuta node app/idiomas.mjs')
  process.exit(0)
}
assert.ok(!action || action === '--check', 'Opciones disponibles: --check o --new <código> <nombre>')
const slots = text => Array.from(text.matchAll(/\{(\w+)\}/g), m => m[1]).sort()
const keys = obj => Object.keys(obj).sort()
const catalogs = {}
for (const file of fs.readdirSync(folder).filter(f => f.endsWith('.json')).sort()) {
  const code = file.slice(0, -5)
  validateCode(code)
  const data = read(file)
  assert.ok(typeof data.name === 'string' && data.name.trim(), file + ' necesita un nombre')
  for (const id of keys(template.messages)) assert.ok(Object.hasOwn(data.messages, id), file + ' · falta ' + id)
  for (const id of keys(data.messages)) assert.ok(Object.hasOwn(template.messages, id), file + ' · sobra ' + id)
  const categories = new Intl.PluralRules(code).resolvedOptions().pluralCategories
  for (const [id, base] of Object.entries(template.messages)) {
    const value = data.messages[id], label = file + ' · ' + id
    const plural = typeof base !== 'string'
    if (plural) {
      assert.ok(value && typeof value === 'object' && value.other, label + ' necesita la forma other')
      for (const key of keys(value)) assert.ok(categories.includes(key), label + ' tiene un plural desconocido · ' + key)
    }
    for (const [form, text] of Object.entries(plural ? value : { other: value })) {
      assert.ok(typeof text === 'string' && text.trim(), label + ' sin texto')
      const expected = plural ? base[form] ?? base.other : base
      // Algunas lenguas escriben "uno" o usan el dual sin mostrar la cifra.
      const required = phrase => slots(phrase).filter(key => !plural || key !== 'count')
      assert.deepEqual(required(text), required(expected), label + ' tiene variables distintas')
      if (plural && form === 'other') assert.deepEqual(slots(text), slots(expected), label + ' necesita la misma cantidad')
      assert.ok(!/[{}]/.test(text.replace(/\{\w+\}/g, '')), label + ' tiene llaves incorrectas')
    }
  }
  catalogs[code] = data
}
assert.ok(catalogs.es && catalogs.en, 'Falta el catálogo español o inglés')
const content = '// Generado por node app/idiomas.mjs a partir de app/idiomas/*.json\nconst catalogs = ' + JSON.stringify(catalogs) + '\n'
if (action === '--check') {
  assert.ok(fs.readFileSync(output, 'utf8').replaceAll('\r\n', '\n') === content, 'Actualiza la tarjeta con node app/idiomas.mjs')
} else fs.writeFileSync(output, content)
console.log(keys(catalogs).join(', ') + ' · ' + keys(template.messages).length + ' textos por idioma')
