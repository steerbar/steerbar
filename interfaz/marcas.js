'use strict'
/* Steerbar · una nota por dentro
   Un texto en Markdown es aquí una lista de líneas. Cada una dice qué es (un título, una casilla…) y lleva sus
   letras en tramos, con sus marcas. Aquí se lee, se escribe y se cambia sin tocar la página: eso es cosa de
   editor.js.

   Lo que la persona no toca vuelve al archivo letra por letra como estaba. Y si algo no se puede decir en
   Markdown, lo que se pierde es la marca, nunca el texto. */

const Marks = (() => {
  /* Una imagen ocupa el sitio de una letra */
  const PICTURE = '\uFFFC'
  /* Más larga, una línea se deja como texto corrido: buscarle marcas tardaría */
  const LONGEST = 20000
  const DEEPEST = 6
  const LISTS = ['point', 'number', 'task']
  /* El destino de una dirección escrita tal cual es ella misma: si se cambian sus letras, cambia él. Con un espacio
     no se confunde con ninguna de verdad. */
  const SELF = ' '

  /* ---------- Tramos ---------- */

  /* `marks` son letras, siempre en este orden: negrita, cursiva, tachado, subrayado y código */
  const LETTERS = 'bismc'
  const plus = (marks, more) => [...LETTERS].filter(x => marks.includes(x) || more.includes(x)).join('')
  const minus = (marks, less) => [...marks].filter(x => !less.includes(x)).join('')
  const run = (text, marks = '', to = '') => ({ text, marks, to })
  const picture = (src, alt = '') => ({ text: PICTURE, marks: '', to: '', src, alt })

  /* Junta los seguidos que son iguales, y quita los vacíos. Una dirección que ya no lo es deja de ser un enlace. */
  function glue(runs) {
    const out = []
    for (const r of runs) {
      const last = out.at(-1)
      if (!r.text) continue
      if (last && !last.src && !r.src && last.marks === r.marks && last.to === r.to) out[out.length - 1] = { ...last, text: last.text + r.text }
      else out.push(r)
    }
    if (out.every(r => r.to !== SELF || WEB.test(r.text))) return out
    return glue(out.flatMap(r => {
      if (r.to !== SELF) return [r]
      const [web = ''] = START.exec(r.text) ?? []
      return [{ ...r, text: web }, { ...r, text: r.text.slice(web.length), to: '' }]
    }))
  }
  const size = runs => runs.reduce((n, r) => n + r.text.length, 0)
  const words = runs => runs.map(r => r.src ? '' : r.text).join('')
  function part(runs, from, to = Infinity) {
    const out = []
    let at = 0
    for (const r of runs) {
      const text = r.text.slice(Math.max(0, from - at), Math.max(0, to - at))
      if (text) out.push({ ...r, text })
      at += r.text.length
    }
    return out
  }
  const plain = runs => glue([run(words(runs))])

  /* ---------- De Markdown a tramos ---------- */

  const PLACE = String.raw`[^()\s<>]{1,2000}(?:\([^()\s]{0,200}\)[^()\s]{0,200})?`
  const TARGET = String.raw`<?(${PLACE})>?(?:\s+"[^"]{0,300}")?`
  /* Una dirección suelta acaba donde ya no puede ser parte de ella: el punto de la frase no lo es */
  const LOOSE = String.raw`https?:\/\/(?:[^\s<>"\x60()]|\([^\s<>"\x60()]{0,200}\)){0,2000}(?:[^\s<>"\x60.,;:!?()[\]{}*_~=\\']|\([^\s<>"\x60()]{0,200}\))`
  const WEB = new RegExp(`^${LOOSE}$`), START = new RegExp(`^${LOOSE}`)
  /* Cada trozo tiene un largo máximo, y lo que lleva una barra delante cuenta como una sola letra. Lo que va entre
     comillas de código, también: ahí dentro no hay marcas. Solo se puede leer de una manera, para no eternizarse. */
  const INSIDE = '\\\\.|`[^`]{1,500}`|`(?![^`]{1,500}`)'
  const between = (sign, not = '') => `((?:${INSIDE}|[^\\\\\`${not}]){1,1000}?)(?<!\\s)${sign}`
  const SIGNS = new RegExp([
    '\\\\([!-/:-@[-`{-~])',
    '(?<!`)(`+)(?!`)(.{1,2000}?)(?<!`)\\2(?!`)',
    `!\\[((?:\\\\.|[^\\\\\\]]){0,500}?)\\]\\(${TARGET}\\)`,
    `\\[((?:${INSIDE}|[^\\\\\`\\]]){1,1000}?)\\]\\(${TARGET}\\)`,
    '<(https?:\\/\\/[^\\s<>]{1,2000})>',
    `(?<![\\w@/])(${LOOSE})`,
    `\\*\\*\\*(?![\\s*])${between('\\*\\*\\*(?!\\*)')}`,
    `\\*\\*(?![\\s*])${between('\\*\\*(?!\\*)')}`,
    `(?<!\\w)__(?![\\s_])${between('__(?!\\w)')}`,
    `~~(?![\\s~])${between('~~(?!~)')}`,
    `==(?![\\s=])${between('==(?!=)')}`,
    `\\*(?![\\s*])((?:${INSIDE}|\\*\\*[^*\\\\]{1,500}\\*\\*|[^\\\\\`*]){1,1000}?)(?<!\\s)\\*(?!\\*)`,
    `(?<!\\w)_(?![\\s_])${between('_(?!\\w)', '_')}`,
  ].join('|'), 'g')
  const KIND = ['bi', 'b', 'b', 's', 'm', 'i', 'i']

  function read(text, marks = '', to = '') {
    if (text.length > LONGEST) return [run(text, marks, to)]
    const out = []
    let at = 0
    for (const m of text.matchAll(SIGNS)) {
      const [all, sign, ticks, code, alt, src, label, target, angled, bare, ...inside] = m, kind = inside.findIndex(x => x !== undefined)
      out.push(run(text.slice(at, m.index), marks, to))
      at = m.index + all.length
      if (sign) out.push(run(sign, marks, to))
      else if (ticks) out.push(run(/^ .*[^ ].* $/.test(code) ? code.slice(1, -1) : code, plus(marks, 'c'), to))
      else if (src) out.push(picture(src, alt))
      // Dentro de un enlace no cabe otro
      else if (target) out.push(...(to ? [run(all, marks, to)] : read(label, marks, target)))
      else if (angled ?? bare) out.push(run(angled ?? bare, marks, to || (WEB.test(angled ?? bare) ? SELF : angled)))
      else out.push(...read(inside[kind], plus(marks, KIND[kind]), to))
    }
    return glue([...out, run(text.slice(at), marks, to)])
  }

  /* ---------- Y de tramos a Markdown ---------- */

  const SIGN = { b: '**', s: '~~', m: '==' }
  const guard = text => text.replace(/[\\`*_~=[\]<]/g, '\\$&').replace(/(https?):\/\//g, '$1\\://')

  /* Una marca no puede empezar ni acabar en un espacio: se le quita a él, que se ve igual */
  function trim(runs) {
    for (const mark of ['b', 'i', 's', 'm', 'to']) {
      const has = r => !!r && !r.src && (mark === 'to' ? r.to : r.marks.includes(mark))
      const goesOn = (r, other) => has(other) && (mark !== 'to' || r.to === other.to)
      const without = (r, text) => mark === 'to' ? { ...r, text, to: '' } : { ...r, text, marks: minus(r.marks, mark) }
      for (let before = null; before !== runs.length;) {
        before = runs.length
        runs = glue(runs.flatMap((r, n) => {
          if (!has(r) || (r.marks.includes('c') && mark !== 'to')) return [r]
          const head = goesOn(r, runs[n - 1]) ? 0 : /^\s*/.exec(r.text)[0].length
          const tail = goesOn(r, runs[n + 1]) || head === r.text.length ? 0 : /\s*$/.exec(r.text)[0].length
          const end = r.text.length - tail
          return [without(r, r.text.slice(0, head)), { ...r, text: r.text.slice(head, end) }, without(r, r.text.slice(end))]
        }))
      }
    }
    return runs
  }

  /* `soft`: la cursiva con `_`. `safe`: con una barra delante de cada signo que no es una marca. */
  function say(runs, soft, safe) {
    const open = []
    let out = ''
    const close = keep => {
      while (open.length > keep) {
        const one = open.pop()
        out += one.length > 1 ? `](${one.slice(1)})` : one === 'i' ? (soft ? '_' : '*') : SIGN[one]
      }
    }
    const needs = r => r.src ? [] : [...(r.to && r.to !== SELF ? ['>' + r.to] : []), ...minus(r.marks, 'c')]
    const reach = (one, n) => { let far = n; while (far < runs.length && !runs[far].src && needs(runs[far]).includes(one)) far++; return far }
    runs.forEach((r, n) => {
      const wanted = needs(r)
      let keep = 0
      while (keep < open.length && wanted.includes(open[keep])) keep++
      close(keep)
      // Primero la que llega más lejos: así las demás caben dentro
      for (const one of wanted.filter(x => !open.includes(x)).map(x => [reach(x, n), x]).sort((a, b) => b[0] - a[0])) {
        open.push(one[1])
        out += one[1].length > 1 ? '[' : one[1] === 'i' ? (soft ? '_' : '*') : SIGN[one[1]]
      }
      if (r.src) out += `![${r.alt ?? ''}](${r.src})`
      else if (r.to === SELF) out += safe ? `<${r.text}>` : r.text
      else if (r.marks.includes('c')) {
        const ticks = '`'.repeat(Math.max(0, ...(r.text.match(/`+/g) ?? []).map(x => x.length)) + 1)
        const pad = /^`|`$|^ .*[^ ].* $/.test(r.text) ? ' ' : ''
        out += ticks + pad + r.text + pad + ticks
      } else out += safe ? guard(r.text) : r.text
    })
    close(0)
    return out
  }

  const shape = runs => JSON.stringify(runs.map(r => [r.text, r.marks, r.to, r.src ?? '', r.src ? r.alt ?? '' : '']))

  /* Una dirección escrita tal cual es siempre un enlace, aunque en pantalla aún no lo parezca: así la leerá cualquiera */
  const LONE = new RegExp(`(?<![\\w@/])${LOOSE}`, 'g')
  const bind = runs => runs.flatMap(r => {
    if (r.src || r.to || r.marks.includes('c')) return [r]
    const out = []
    let at = 0
    for (const { 0: web, index } of r.text.matchAll(LONE)) {
      out.push({ ...r, text: r.text.slice(at, index) }, { ...r, text: web, to: SELF })
      at = index + web.length
    }
    return [...out, { ...r, text: r.text.slice(at) }]
  })

  /* Con los menos signos posibles, y comprobando que al volver a leerlo sale lo mismo */
  function write(runs) {
    const tidy = trim(glue(bind(runs))), wanted = shape(tidy)
    if (size(tidy) > LONGEST) return words(tidy)
    for (const [soft, safe] of [[false, false], [true, false], [false, true], [true, true]]) {
      const text = say(tidy, soft, safe)
      if (shape(read(text)) === wanted) return text
    }
    return say(tidy.map(r => r.src ? r : run(r.text)), false, true)
  }

  /* ---------- Líneas ---------- */

  const RULE = /^ {0,3}([-*_])(?:\s*\1){2,}\s*$/
  const HEAD = /^ {0,3}(#{1,6})(?:\s+(.*))?$/
  const ITEM = /^(\s*)([-*+]|(\d{1,9})([.)]))(?:\s+(.*))?$/
  const TASK = /^\[([ xX])\](?:\s+(.*))?$/
  const QUOTE = /^ {0,3}>\s?(.*)$/
  const FENCE = /^\s*(`{3,}|~{3,})\s*([^`]*?)\s*$/

  const line = (is = 'text', runs = [], more = {}) => ({ is, deep: 0, done: false, runs, ...more })
  const keyOf = l => l.is + l.deep + l.done + shape(l.runs)
  /* Sigue como estaba en el archivo */
  const intact = l => l.row !== undefined && l.key === keyOf(l)
  const wide = space => space.replaceAll('\t', '    ').length

  /* `levels` es la sangría de cada lista en la que se está */
  function one(row, levels = []) {
    const head = HEAD.exec(row), item = ITEM.exec(row), quote = QUOTE.exec(row)
    if (RULE.test(row)) { levels.length = 0; return line('rule') }
    if (head) { levels.length = 0; return line('h' + head[1].length, read(head[2] ?? '')) }
    if (item) {
      const [, space, , num, sign, rest = ''] = item, in_ = wide(space), task = num ? null : TASK.exec(rest)
      while (levels.length && in_ < levels.at(-1)) levels.pop()
      if (!levels.length || in_ >= levels.at(-1) + 2) levels.push(in_)
      const deep = Math.min(levels.length - 1, DEEPEST)
      if (num) return line('number', read(rest), { deep, sign, num: +num })
      return line(task ? 'task' : 'point', read(task ? task[2] ?? '' : rest), { deep, sign: item[2], done: !!task && task[1] !== ' ' })
    }
    if (quote) { levels.length = 0; return line('quote', read(quote[1])) }
    // Lo que sigue a un punto con su sangría es de ese punto. Una línea vacía no acaba la lista.
    const space = /^\s*/.exec(row)[0], deep = row.trim() ? levels.filter(x => x < wide(space)).length : 0
    if (row.trim() && !deep) levels.length = 0
    return line('text', read(deep ? row.slice(space.length) : row), { deep: Math.min(deep, DEEPEST) })
  }

  /* El texto de una página, en líneas */
  function open(text) {
    const rows = text.split(/\r\n|\r|\n/), lines = [], levels = []
    if (rows.length > 1 && !rows.at(-1)) rows.pop()
    for (let n = 0; n < rows.length; n++) {
      const mark = FENCE.exec(rows[n])
      if (!mark) {
        const l = one(rows[n], levels)
        lines.push({ ...l, row: rows[n], key: keyOf(l) })
        continue
      }
      const fence = { open: rows[n], close: null }, from = lines.length
      for (n++; n < rows.length; n++) {
        const end = FENCE.exec(rows[n])
        if (end && !end[2] && end[1][0] === mark[1][0] && end[1].length >= mark[1].length) { fence.close = rows[n]; break }
        lines.push(line('code', glue([run(rows[n])]), { fence }))
      }
      // Vacío también se tiene que poder escribir dentro
      if (lines.length === from) lines.push(line('code', [], { fence, hollow: true }))
    }
    number(lines).forEach((num, n) => { if (num) lines[n].was = num[1] })
    return lines
  }

  /* Qué número lleva cada una de las numeradas, y cuál llevaba la de antes. Las que no se han movido conservan el
     suyo, aunque en el archivo sean todas un 1. */
  function number(lines) {
    const last = []
    return lines.map(l => {
      if (l.is === 'text' && (l.deep || !l.runs.length)) return null
      if (!LISTS.includes(l.is)) { last.length = 0; return null }
      last.length = Math.min(last.length, l.deep + 1)
      const before = last[l.deep] ?? null
      if (l.is !== 'number') { last[l.deep] = null; return null }
      const own = l.num !== undefined && (l.was === undefined || l.was === before)
      return [last[l.deep] = own ? l.num : (before ?? 0) + 1, before]
    })
  }

  /* Vuelve a ser texto */
  function save(lines) {
    const out = [], nums = number(lines), dents = [], bodies = []
    lines.forEach((l, n) => {
      if (l.is === 'code') {
        const { fence } = l, first = lines[n - 1]?.is !== 'code' || lines[n - 1].fence !== fence, last = lines[n + 1]?.is !== 'code' || lines[n + 1].fence !== fence
        if (first) out.push(fenced(lines, n)[0])
        if (!l.hollow || l.runs.length) out.push(words(l.runs))
        if (last) out.push(fenced(lines, n)[1])
        dents.length = bodies.length = 0
        return
      }
      const listed = LISTS.includes(l.is), num = nums[n]?.[0]
      let row = l.row
      if (!intact(l) || (num && num !== l.num)) {
        const deep = Math.min(l.deep, bodies.length), text = write(l.runs)
        const dent = deep ? listed && dents[deep] || ' '.repeat(bodies[deep - 1]) : listed && dents[0] || ''
        if (l.is === 'number') row = `${dent}${num}${l.sign === ')' ? ')' : '.'} ${text}`
        else if (l.is === 'task') row = `${dent}${bullet(l)} [${l.done ? 'x' : ' '}] ${text}`
        else if (l.is === 'point') row = `${dent}${bullet(l)} ${TASK.test(text) ? '\\' : ''}${text}`
        else if (l.is === 'quote') row = ('> ' + text).trimEnd()
        // Tres guiones debajo de un texto lo convertirían en título en otros programas
        else if (l.is === 'rule') row = out.at(-1)?.trim() ? '***' : '---'
        else if (l.is === 'text') row = dent + (one(text).is === 'text' && !FENCE.test(text) ? text : text.replace(/^\s*\d*/, '$&\\'))
        else row = '#'.repeat(+l.is[1]) + ' ' + text
      }
      if (listed) {
        const [, space, mark] = ITEM.exec(row), deep = Math.min(l.deep, bodies.length)
        dents.length = bodies.length = deep
        dents.push(space)
        bodies.push(wide(space) + mark.length + 1)
      } else if (row.trim() && !l.deep) dents.length = bodies.length = 0
      out.push(row)
    })
    return out.join('\n') + '\n'
  }
  const bullet = l => '-*+'.includes(l.sign ?? ' ') ? l.sign : '-'

  /* Cómo se abre y se cierra ese código. Si dentro hay algo que lo cerraría antes de tiempo, con más comillas. */
  function fenced(lines, n) {
    const { fence } = lines[n], [, marks, lang] = FENCE.exec(fence?.open ?? '```')
    let from = n, to = n
    while (lines[from - 1]?.is === 'code' && lines[from - 1].fence === fence) from--
    while (lines[to + 1]?.is === 'code' && lines[to + 1].fence === fence) to++
    const inside = lines.slice(from, to + 1).map(l => FENCE.exec(words(l.runs))).filter(x => x && x[1][0] === marks[0] && x[1].length >= marks.length)
    if (!inside.length) return [fence?.open ?? marks, fence?.close ?? marks]
    const more = marks[0].repeat(Math.max(...inside.map(x => x[1].length)) + 1)
    return [more + lang, more]
  }

  /* ---------- Cambios ---------- */
  /* Reciben y devuelven { lines, a, b }: las líneas y lo seleccionado, de `a` a `b`, como { n: línea, at: letra }.
     Una línea que no cambia es el mismo objeto. */

  const swap = (lines, from, to, ...put) => [...lines.slice(0, from), ...put, ...lines.slice(to)]
  const caret = (lines, n, at = 0) => ({ lines, a: { n, at }, b: { n, at } })
  const chosen = ({ a, b }) => a.n !== b.n || a.at !== b.at
  /* En el código no hay marcas ni imágenes */
  const suit = (l, runs) => l.is === 'code' ? plain(runs) : glue(runs)

  function erase(state) {
    const { lines, a, b } = state
    if (!chosen(state)) return state
    // Líneas enteras: se van ellas, y la de después se queda como es
    if (!a.at && !b.at) return caret(swap(lines, a.n, b.n), a.n)
    const first = lines[a.n], runs = suit(first, [...part(first.runs, 0, a.at), ...part(lines[b.n].runs, b.at)])
    // Una raya no tiene letras: si se ha cogido entera, se va
    return caret(swap(lines, a.n, b.n + 1, first.is === 'rule' ? line('text', runs) : { ...first, runs }), a.n, a.at)
  }

  /* Con las marcas de la letra de antes. Dentro de un enlace, lo escrito es suyo; en sus bordes, no. */
  function type(state, text, marks = null, to = null) {
    const { lines, a } = erase(state), l = lines[a.n]
    const left = part(l.runs, 0, a.at).at(-1) ?? l.runs[0], inside = a.at && left.to && part(l.runs, a.at)[0]?.to === left.to ? left.to : ''
    const more = run(text, marks ?? (left && !left.src ? left.marks : ''), to ?? inside)
    const runs = suit(l, [...part(l.runs, 0, a.at), more, ...part(l.runs, a.at)])
    return caret(swap(lines, a.n, a.n + 1, l.is === 'rule' ? line('text', [more]) : { ...l, runs }), a.n, l.is === 'rule' ? text.length : a.at + text.length)
  }

  /* Intro */
  function split(state) {
    const { lines, a } = erase(state), l = lines[a.n], text = words(l.runs), empty = !size(l.runs)
    const left = { ...l, runs: glue(part(l.runs, 0, a.at)) }, right = glue(part(l.runs, a.at)), put = (...all) => swap(lines, a.n, a.n + 1, ...all)
    if (l.is === 'rule') return caret(put(l, line()), a.n + 1)
    if (l.is === 'text' && !right.length && !l.deep) {
      if (/^(-{3,}|\*{3,}|_{3,})$/.test(text)) return caret(put(line('rule'), line()), a.n + 1)
      if (/^(`{3,}|~{3,})[\w+#.-]*$/.test(text)) return caret(put(line('code', [], { fence: { open: text, close: FENCE.exec(text)[1] } })), a.n)
    }
    if (l.is === 'code') {
      const next = lines[a.n + 1], before = lines[a.n - 1], inside = x => x?.is === 'code' && x.fence === l.fence
      // Otro Intro al final, en blanco, y se sale
      if (empty && inside(before) && !inside(next)) return caret(put(line()), a.n)
      const space = /^[ \t]*/.exec(words(left.runs))[0]
      return caret(put(left, { ...line('code', glue([run(space), ...right])), fence: l.fence }), a.n + 1, space.length)
    }
    if (empty && (LISTS.includes(l.is) || l.is === 'quote')) return caret(put(l.deep ? { ...l, deep: l.deep - 1, done: false } : line()), a.n)
    const title = l.is[0] === 'h', next = title ? line() : line(l.is, [], { deep: l.deep, sign: l.sign })
    // Al principio se abre sitio encima, y lo escrito sigue siendo lo que era
    if (!a.at && !empty) return caret(put(next, l), a.n + 1)
    return caret(put(left, { ...next, runs: right }), a.n + 1)
  }

  /* Mayúsculas e Intro: otra línea del mismo punto */
  function wrap(state) {
    const { lines, a } = erase(state), l = lines[a.n]
    if (!LISTS.includes(l.is)) return split({ lines, a, b: a })
    return caret(swap(lines, a.n, a.n + 1, { ...l, runs: glue(part(l.runs, 0, a.at)) }, line('text', glue(part(l.runs, a.at)), { deep: l.deep + 1 })), a.n + 1)
  }

  /* Borrar hacia atrás al principio de una línea: primero deja de ser lo que era, y luego se junta con la de antes */
  function back({ lines, a }) {
    const l = lines[a.n], before = lines[a.n - 1], put = more => caret(swap(lines, a.n, a.n + 1, { ...l, ...more }), a.n)
    const inside = l.is === 'code' && before?.is === 'code' && before.fence === l.fence
    if (LISTS.includes(l.is) && l.deep) return put({ deep: l.deep - 1 })
    if (l.is !== 'text' && !inside) return caret(swap(lines, a.n, a.n + 1, line('text', l.runs)), a.n)
    if (l.deep && !LISTS.includes(before?.is)) return put({ deep: 0 })
    return before ? join(lines, a.n - 1) : caret(lines, a.n)
  }

  /* Borrar hacia delante al final */
  const ahead = ({ lines, a }) => lines[a.n + 1] ? join(lines, a.n) : caret(lines, a.n, a.at)

  /* Junta la línea `n` con la siguiente */
  function join(lines, n) {
    const l = lines[n], next = lines[n + 1], at = size(l.runs)
    // Junto a una raya o a una línea vacía, lo que se va son ellas
    if (next.is === 'rule') return caret(swap(lines, n + 1, n + 2), n, at)
    if (l.is === 'rule' || (l.is === 'text' && !at)) return caret(swap(lines, n, n + 1), n)
    return caret(swap(lines, n, n + 2, { ...l, runs: suit(l, [...l.runs, ...next.runs]) }), n, at)
  }

  /* Las líneas que toca lo seleccionado. Si acaba al principio de una, esa no cuenta. */
  const touched = ({ a, b }) => [a.n, b.n > a.n && !b.at ? b.n - 1 : b.n]

  /* Las convierte en eso o, si ya lo son todas, en texto */
  function turn(state, is) {
    const { lines, a, b } = state, [from, to] = touched(state), all = lines.slice(from, to + 1)
    const off = all.every(l => l.is === is), fence = { open: '```', close: '```' }
    const next = all.map(l => {
      if (l.is === 'rule' || (l.is === is && !off)) return l
      if (off) return line('text', l.runs)
      const deep = LISTS.includes(is) && LISTS.includes(l.is) ? l.deep : 0
      return is === 'code' ? line(is, plain(l.runs), { fence }) : line(is, l.runs, { deep, done: l.done })
    })
    const fit = p => ({ n: p.n, at: Math.min(p.at, size((next[p.n - from] ?? lines[p.n]).runs)) })
    return { lines: swap(lines, from, to + 1, ...next), a: fit(a), b: fit(b) }
  }

  /* Más o menos adentro, con lo que cuelga de ellas */
  function nest(state, by) {
    const { lines, a, b } = state, [from, to] = touched(state), top = lines[from]
    if (!LISTS.includes(top.is)) return state
    let end = to
    while (lines[end + 1]?.deep > top.deep) end++
    let above = from - 1
    while (above >= 0 && lines[above].is === 'text' && (lines[above].deep || !lines[above].runs.length)) above--
    const most = LISTS.includes(lines[above]?.is) ? Math.min(DEEPEST, lines[above].deep + 1) : 0
    if (top.deep + by < 0 || top.deep + by > most) return state
    return { lines: swap(lines, from, end + 1, ...lines.slice(from, end + 1).map(l => LISTS.includes(l.is) || l.deep ? { ...l, deep: Math.min(DEEPEST, Math.max(0, l.deep + by)) } : l)), a, b }
  }

  /* Las sube o las baja un puesto */
  function move(state, by) {
    const { lines, a, b } = state, [from, to] = touched(state), other = by < 0 ? from - 1 : to + 1
    if (!lines[other]) return state
    const all = lines.slice(from, to + 1), next = by < 0 ? swap(lines, other, to + 1, ...all, lines[other]) : swap(lines, from, other + 1, lines[other], ...all)
    return { lines: next, a: { ...a, n: a.n + by }, b: { ...b, n: b.n + by } }
  }

  const check = ({ lines, a, b }, n) => ({ lines: swap(lines, n, n + 1, { ...lines[n], done: !lines[n].done }), a, b })

  /* Lo seleccionado, línea a línea, con `change` hecho a sus tramos */
  function paint({ lines, a, b }, change) {
    const next = lines.map((l, n) => {
      if (n < a.n || n > b.n || l.is === 'code') return l
      const from = n === a.n ? a.at : 0, to = n === b.n ? b.at : size(l.runs)
      return from === to ? l : { ...l, runs: glue([...part(l.runs, 0, from), ...part(l.runs, from, to).map(r => r.src ? r : change(r)), ...part(l.runs, to)]) }
    })
    return { lines: next, a, b }
  }
  const picked = ({ lines, a, b }) => lines.slice(a.n, b.n + 1).flatMap((l, i, all) => l.is === 'code' ? [] : part(l.runs, i ? 0 : a.at, i === all.length - 1 ? b.at : Infinity)).filter(r => !r.src && r.text.trim())
  /* Las marcas que tiene todo lo seleccionado o, sin nada, lo que hay antes del cursor */
  function marksOf(state) {
    const { lines, a } = state, l = lines[a.n]
    if (!chosen(state)) return (part(l.runs, 0, a.at).at(-1) ?? l.runs[0])?.marks ?? ''
    const all = picked(state)
    return [...LETTERS].filter(x => all.length && all.every(r => r.marks.includes(x))).join('')
  }
  const mark = (state, letter) => { const on = marksOf(state).includes(letter); return paint(state, r => ({ ...r, marks: on ? minus(r.marks, letter) : plus(r.marks, letter) })) }

  /* El enlace en el que está el cursor, de dónde a dónde */
  function linkAt({ lines, a, b }) {
    let at = 0
    const l = lines[a.n], inside = l.runs.map(r => ({ from: at, to: at += r.text.length, r })).filter(x => x.r.to && x.from <= a.at && x.to >= a.at)
    const hit = inside.at(-1)
    if (!hit || a.n !== b.n || b.at > hit.to) return null
    // Con una palabra en negrita dentro son varios tramos del mismo
    let [from, to] = [hit.from, hit.to]
    at = 0
    for (const r of l.runs) { const end = at + r.text.length; if (r.to === hit.r.to && (end === from || at === to)) { from = Math.min(from, at); to = Math.max(to, end) } at = end }
    return { to: hit.r.to === SELF ? hit.r.text : hit.r.to, a: { n: a.n, at: from }, b: { n: a.n, at: to } }
  }
  /* Sin nada seleccionado escribe la dirección; sin dirección, deja de ser un enlace */
  function link(state, to) {
    const own = linkAt(state), where = chosen(state) || !own ? state : { ...state, a: own.a, b: own.b }
    if (!chosen(where)) return to ? type(state, to, '', WEB.test(to) ? SELF : to) : state
    // La que se lee tal cual se cambia por la otra, letras incluidas
    if (to && own && part(where.lines[where.a.n].runs, where.a.at, where.b.at).every(r => r.to === SELF)) return type(where, to, null, WEB.test(to) ? SELF : to)
    return { ...paint(where, r => ({ ...r, to })), a: where.b, b: where.b }
  }
  const isWeb = to => /^https?:\/\//i.test(to ?? '')
  /* Una dirección tal como se puede escribir en el archivo */
  const reach = to => new RegExp(`^${PLACE}$`).test(to) ? to : to.replace(/[\s<>()]/g, x => '%' + x.charCodeAt(0).toString(16).padStart(2, '0'))

  /* Un trozo aparte, para copiarlo */
  function clip({ lines, a, b }) {
    return lines.slice(a.n, b.n + 1).map((l, i, all) => {
      const from = i ? 0 : a.at, to = i === all.length - 1 ? b.at : Infinity
      return from || to < size(l.runs) ? { ...l, runs: part(l.runs, from, to), hollow: false } : l
    })
  }

  /* Mete esas líneas donde está el cursor */
  function put(state, more) {
    const { lines, a } = erase(state), l = lines[a.n], left = part(l.runs, 0, a.at), right = part(l.runs, a.at)
    // Lo que viene de otra parte del texto ya no es la línea que era
    const all = more.map(({ is, deep, done, runs, sign, fence }) => ({ is, deep, done, runs: glue(runs), sign, fence }))
    if (l.is === 'code') all.forEach((x, i) => { all[i] = { ...line('code', plain(x.runs)), fence: l.fence } })
    const alone = all.length === 1 && (all[0].is === 'text' || l.is === 'code'), blank = l.is === 'rule' || !size(l.runs)
    if (alone) return caret(swap(lines, a.n, a.n + 1, { ...(l.is === 'rule' ? line() : l), runs: suit(l, [...left, ...all[0].runs, ...right]) }), a.n, a.at + size(all[0].runs))
    if (blank && l.is !== 'code') {
      const end = all.at(-1)
      return caret(swap(lines, a.n, a.n + 1, ...all), a.n + all.length - 1, size(end.runs))
    }
    const last = all.length > 1 ? all.at(-1) : line(l.is, [], { deep: l.deep, sign: l.sign, fence: l.fence }), first = { ...l, runs: suit(l, [...left, ...all[0].runs]) }
    if (all.length === 1) return caret(swap(lines, a.n, a.n + 1, first, ...(right.length ? [{ ...last, runs: right }] : [])), a.n, size(first.runs))
    return caret(swap(lines, a.n, a.n + 1, first, ...all.slice(1, -1), { ...last, runs: suit(last, [...last.runs, ...right]) }), a.n + all.length - 1, size(last.runs))
  }

  /* Una imagen va en su propia línea, y se sigue escribiendo debajo */
  function show(state, src, alt = '') {
    const { lines, a } = erase(state), l = lines[a.n], own = line('text', [picture(src, alt)]), under = lines[a.n + 1]
    const from = size(l.runs) || l.is !== 'text' ? a.n + 1 : a.n
    const more = under && under.is === 'text' && !size(under.runs) ? [] : [line()]
    return caret(swap(lines, from, from > a.n ? from : a.n + 1, own, ...more), from + 1)
  }

  /* ---------- Lo que se escribe con signos ---------- */

  const SHORT = [[/^#$/, 'h1'], [/^##$/, 'h2'], [/^###$/, 'h3'], [/^[-*+]$/, 'point'], [/^1[.)]$/, 'number'], [/^\[ ?\]$/, 'task'], [/^\[[xX]\]$/, 'task', true], [/^>$/, 'quote']]
  /* Al pulsar el espacio detrás de «#», «-», «1.», «[]» o «>» al principio de una línea */
  function begin({ lines, a }) {
    const l = lines[a.n]
    if (l.is !== 'text' && !(l.is === 'point' && /^\[[ xX]?\]$/.test(words(part(l.runs, 0, a.at))))) return null
    const sign = words(part(l.runs, 0, a.at)), found = SHORT.find(([shape]) => shape.test(sign))
    return found ? caret(swap(lines, a.n, a.n + 1, line(found[1], part(l.runs, a.at), { deep: l.is === 'point' ? l.deep : 0, done: !!found[2] })), a.n) : null
  }

  /* Al cerrar una marca o acabar una dirección, con un espacio o con Intro (sin nada): `**así**`,
     `[esto](https://…)`. Solo lo que acaba justo ahí. */
  function finish({ lines, a }, typed) {
    const l = lines[a.n], left = part(l.runs, 0, a.at), last = left.at(-1), over = !typed.trim()
    if (l.is === 'code' || !last || last.src || last.to || last.marks.includes('c')) return null
    const [text, tail] = typed === ' ' ? [last.text.slice(0, -1), ' '] : [last.text, ''], start = a.at - last.text.length
    let hit = null
    for (const m of text.slice(-2100).matchAll(SIGNS)) if (m.index + m[0].length === Math.min(text.length, 2100)) hit = m
    // Las direcciones, al dejar un espacio detrás; las marcas, al cerrarlas. Una multiplicación no es una marca.
    if (!hit || hit[1] || (hit[9] ? !over : over) || /[\w*_~=`]/.test(text[text.length - hit[0].length - 1] ?? '')) return null
    const made = read(hit[0], last.marks), from = start + text.length - hit[0].length
    const runs = glue([...part(l.runs, 0, from), ...made, run(tail, last.marks), ...part(l.runs, a.at)])
    return { ...caret(swap(lines, a.n, a.n + 1, { ...l, runs }), a.n, from + size(made) + tail.length), closed: true }
  }

  return {
    PICTURE, LISTS, LETTERS, SELF, line, run, picture, glue, size, words, part, plus, minus, read, write, open, save, number, keyOf,
    erase, type, split, wrap, back, ahead, turn, nest, move, check, mark, marksOf, link, linkAt, isWeb, reach, clip, put, show, begin, finish, chosen,
  }
})()
