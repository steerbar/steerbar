'use strict'
/* Steerbar · títulos cortos en las pestañas
   En una pestaña caben dos o tres palabras. Si el nombre de la conversación no cabe, se queda con las que más
   dicen: las puntúa un modelo diminuto que va dentro (titler.js), así que no sale nada del ordenador. El nombre
   entero sigue en la tarjeta y al pasar el ratón. */

/* Sin una de estas, el título diría lo contrario: no se toca */
const DENIES = /(?<![\p{L}\p{N}])(?:no|ni|sin|nunca|nada|not|never|without|cannot|\p{L}+n['’]t|pas|sans|jamais|nicht|nie|ohne|keine?[nmrs]?|non|senza|mai|não|sem)(?![\p{L}\p{N}])/iu
/* El modelo solo sabe idiomas con nuestras letras */
const FOREIGN = /[^\P{L}\p{Script=Latin}]/u
/* Valen para casi cualquier título, así que solo salen si no hay otra cosa */
const USUAL = new Set(('session sesión add build change changes check create fix help implement improve improvements make new project review set setup update use write '
  + 'añadir actualizar arreglar cambiar cambio cambios corregir crear hacer implementar mejorar mejora mejoras mirar nueva nuevas nuevo nuevos pasar poner probar proyecto quitar revisar ver hola puedes '
  + 'ajouter améliorer changer corriger créer faire modifier nouveau nouveaux nouvelle nouvelles ändern beheben ein eine erstellen hinzufügen neue neuen neuer neues verbessern '
  + 'aggiungere correggere creare migliorare nuova nuove nuovi nuovo adicionar corrigir criar melhorar nova novas novo novos').split(' '))
/* «Subir el salto», «Créer une page»: lo primero es la orden, y dice menos que lo que viene detrás */
const ORDERS = /^\s*\p{L}+[aeií]r(?:l[aeo]s?)? (?:el|las?|los|una?|unos|unas|mis?|al?|os?|as|uma?|les?|des|une) /iu
/* Lo que ya se dice en corto, lo que partido no dice nada y la última palabra de un título que ya venía cortado */
const SAYINGS = [[/\s\S+(?:…|\.{3})$/, ''], [/\bstate of (?:the )?art\b/gi, ''], [/\b(?:texto a voz|text[ -]to[ -]speech)\b/gi, 'TTS'], [/\b(?:voz a texto|speech[ -]to[ -]text)\b/gi, 'STT'], [/\bpull request\b/gi, 'PR'], [/\bopen source\b/gi, 'open\u00a0source']]
const EDGES = /^[\s"'“”‘’«»([{<*`¿¡.,;:!?…–—-]+|[\s"'“”‘’«»)\]}>*`.,;:!?…–—-]+$/g

let titler = null, ruler = null
const scored = new Map()      // el modelo tarda un par de milisegundos por título, y la tarjeta se dibuja a cada momento
function wordsOf(title) {
  if (scored.has(title)) return scored.get(title)
  if (scored.size > 200) scored.clear()
  titler ??= new Titler(Uint8Array.from(atob(TITLER_MODEL), c => c.charCodeAt(0)).buffer)
  const text = SAYINGS.reduce((t, [long, short]) => t.replace(long, short), title.trim()), parts = titler.words(text).words
  // Para el modelo «v2.3.1» son tres palabras: aquí es una, y vale lo que la mejor. Las suyas empiezan en el espacio.
  const words = Array.from(text.matchAll(/[^ \n\t]+/g), m => ({
    text: m[0].replace(EDGES, ''),
    score: Math.max(0, ...parts.filter(p => p.start >= m.index - 1 && p.end <= m.index + m[0].length).map(p => p.score)),
  })).filter(w => /[^a-z]|../.test(w.text) && w.score >= .5).map(({ text, score }, i) => ({
    text, plain: text.toLowerCase(),
    worth: Math.log(score / (1 - Math.min(score, .9999))) - (USUAL.has(text.toLowerCase()) || !i && ORDERS.test(title) ? 4 : 0),
  }))
  scored.set(title, words)
  return words
}

function widthOf(text) {
  if (!ruler) {
    ruler = document.createElement('canvas').getContext('2d')
    ruler.font = '14px ' + getComputedStyle(document.body).fontFamily      // la de `.tab`
  }
  return ruler.measureText(text).width
}

/* Las palabras seguidas que más dicen, de las que caben en `room`: a igualdad, las primeras, que suelen ser el tema.
   Si no cabe ninguna, la mejor, y la pestaña le apaga el final. `repeated` son las que salen también en otra pestaña: con ellas no se distinguen. */
function shorten(title, room, repeated = new Set()) {
  if (widthOf(title) <= room || DENIES.test(title) || FOREIGN.test(title)) return title
  const all = wordsOf(title), telling = all.filter(w => w.worth > 2 && !repeated.has(w.plain)), words = telling.length ? telling : all
  let best = null
  words.forEach((_, from) => {
    for (let to = from + 1, worth = 0; to <= words.length; to++) {
      const text = words.slice(from, to).map(w => w.text).join(' ').replace(/^\p{Ll}+(?= |$)/u, x => x[0].toUpperCase() + x.slice(1)), fits = widthOf(text) <= room
      if (!fits && to > from + 1) break
      worth += words[to - 1].worth - .3 * from
      if (!best || fits > best.fits || fits === best.fits && worth > best.worth) best = { text, fits, worth }
    }
  })
  return best?.text ?? title
}

/* Lo que pone en cada pestaña. `space` es lo que se reparten entre todas; `most`, lo que puede medir la que miras. */
function tabNames(list, now, space, most) {
  const whole = new Map(list.map(([key, s]) => [key, s ? called(s) : tr('tabs.new')]))
  if (!preferences.shortTitles) return whole
  const seen = new Map(), names = new Map(), used = new Map()
  for (const title of whole.values()) for (const word of new Set(wordsOf(title).map(w => w.plain))) seen.set(word, (seen.get(word) ?? 0) + 1)
  const repeated = new Set([...seen.keys()].filter(word => seen.get(word) > 1))
  // Lo que no es letra: los márgenes (tarjeta.css), el rayo de la que se lee de una ventana y la × de una cerrada
  const edge = (key, s) => (crowded(list) ? 18 : preferences.width < 318 ? 24 : 28) + (key === 'ventana' ? 21 : 0) + (s && !s.online ? 22 : 0)
  const put = ([key, s], width) => {
    const title = whole.get(key), room = Math.min(width, key === now ? most : 104) - edge(key, s)
    const name = !s || preferences.aliases.has(sessionRef(s)) ? title : shorten(title, room, repeated)
    names.set(key, name)
    used.set(key, Math.min(room, widthOf(name)) + edge(key, s))
  }
  for (const tab of list) put(tab, space / list.length)
  // Lo que les sobra a unas lo aprovechan otras. La que miras, la última: su nombre ya sale en la tarjeta.
  let spare = space - [...used.values()].reduce((sum, width) => sum + width, 0)
  for (const tab of [...list].sort(([x], [y]) => (x === now) - (y === now))) {
    const before = used.get(tab[0])
    put(tab, before + spare)
    spare -= used.get(tab[0]) - before
  }
  // Dos iguales no se distinguen: esas se quedan enteras
  const alike = [...names.values()].map(name => name.toLowerCase())
  for (const [key, name] of [...names]) if (alike.filter(x => x === name.toLowerCase()).length > 1) names.set(key, whole.get(key))
  return names
}
const crowded = list => list.length > 3
