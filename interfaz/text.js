'use strict'
/* Steerbar · texto del agente
   Enseña el Markdown que escribe Claude creando nodos, nunca HTML: lo que diga el agente no
   puede convertirse en código. */

function el(tag, cls, text) {
  const e = document.createElement(tag)
  if (cls) e.className = cls
  if (text != null) e.textContent = text
  return e
}

/* Cada trozo tiene un largo máximo: sin él, una línea larguísima de corchetes tardaría minutos */
const INLINE = /(`{1,3})(.{1,2000}?)\1|\*\*\*(?!\s)(.{1,1000}?)\*\*\*|\*\*(.{1,1000}?)\*\*|(?<!\w)__(?!\s)(.{1,1000}?)__(?!\w)|~~(?!\s)(.{1,1000}?)~~|(?<![\w*])\*(?!\s)([^*\n]{1,1000}?)\*(?![\w*])|(?<!\w)_(?!\s)([^_\n]{1,1000}?)_(?!\w)|\[([^\]\n]{1,500})\]\(<?([^()\s<>]{1,2000}(?:\([^()\s]{0,200}\)[^()\s]{0,200})?)>?(?:\s+"[^"\n]{0,300}")?\)/g
const LONGEST = 20000

/* `Get-ChildItem` y `-Force` no se parten por el guion: con «-» en una línea y «Force» en otra, un comando
   parece otra cosa */
function unbroken(text) {
  if (text.length > LONGEST) return [text]
  const out = []
  let at = 0
  for (const { 0: name, index } of text.matchAll(/[\w.$]{0,30}-[\w.-]{1,30}/g)) {
    if (name.length > 24) continue
    out.push(text.slice(at, index), el('span', 'unbroken', name))
    at = index + name.length
  }
  return [...out, text.slice(at)]
}

/* Con `whole`, lo que se va a aprobar: nada de lo que hay escrito puede quedarse sin salir. Las marcas también se
   ven, más flojas: en `rm *.o *.js` los asteriscos no son para poner nada en cursiva. */
function inline(text, whole = false) {
  if (text.length > LONGEST) return [text]
  const out = []
  let at = 0
  for (const m of text.matchAll(INLINE)) {
    const [all, , code, both, stars, lines, gone, star, bar, link, to] = m
    out.push(text.slice(at, m.index))
    at = m.index + all.length
    if (code) { const e = el('code'); e.append(...unbroken(code)); out.push(e); continue }
    const bold = both ?? stars ?? lines, e = el(bold ? 'b' : gone ? 's' : star ?? bar ? 'i' : 'u')
    const words = inline(bold ?? gone ?? star ?? bar ?? link, whole)
    if (both) { const i = el('i'); i.append(...words); e.append(i) } else e.append(...words)
    if (link) e.title = to
    else if (whole) { const mark = both ? '***' : all.startsWith(all[0] + all[0]) ? all[0] + all[0] : all[0]; e.prepend(el('span', 'sign', mark)); e.append(el('span', 'sign', mark)) }
    out.push(e)
    if (link && whole) out.push(' (' + all.slice(all.indexOf('](') + 2, -1) + ')')
  }
  return [...out, text.slice(at)]
}

const MARK = /^(\s*)(#{1,6}|[-*+]|\d{1,9}[.)])\s+(.*)$/
const FENCE = /^(\s*)(`{3,}|~{3,})\s*(.*?)\s*$/
const RULE = /^\s*([-*_])(?:\s*\1){2,}\s*$/
const DASHES = /^\s*\|?\s*:?-+:?\s*(?:\|\s*:?-+:?\s*)*\|?\s*$/
const cells = row => row.trim().replace(/^\||(?<!\\)\|$/g, '').split(/(?<!\\)\|/).map(cell => cell.trim().replaceAll('\\|', '|'))

function table(rows, whole) {
  const [head, dashes, ...body] = rows.map(cells), sides = dashes.map(d => (d.endsWith(':') ? d.startsWith(':') ? 'center' : 'right' : ''))
  const box = el('div', 'table'), grid = box.appendChild(el('table'))
  for (const [n, row] of [head, ...body].entries()) {
    const line = grid.appendChild(el('tr'))
    // Si a una fila le sobran celdas también se enseñan
    for (let i = 0; i < Math.max(head.length, row.length); i++) {
      const cell = line.appendChild(el(n ? 'td' : 'th'))
      if (sides[i]) cell.style.textAlign = sides[i]
      cell.append(...inline(row[i] ?? '', whole))
    }
  }
  return box
}

function rich(text, whole = false, depth = 0) {
  const box = document.createDocumentFragment()
  // Los colores de la terminal no son texto
  const rows = (whole ? text : text.replace(/\x1b\[[0-9;?]*[A-Za-z]/g, '')).trim().split(/\r\n|\r|\n/)
  let level = 0                       // la sangría de la lista en la que está
  for (let n = 0; n < rows.length; n++) {
    const line = rows[n], fence = FENCE.exec(line)
    if (fence && !(fence[2][0] === '`' && fence[3].includes('`'))) {
      const [, before, marks, info] = fence, code = el('pre')
      // De «```powershell» basta con el bloque. Si detrás hay algo más, se lee.
      if (info && (whole || !/^[\w+#.-]+$/.test(info))) box.append(el('div', 'line code-name', info))
      for (n++; n < rows.length; n++) {
        const end = FENCE.exec(rows[n])
        if (end && end[2][0] === marks[0] && end[2].length >= marks.length && !end[3]) break
        code.append((rows[n].startsWith(before) ? rows[n].slice(before.length) : rows[n]) + '\n')
      }
      code.replaceChildren(...unbroken(code.textContent))
      box.append(code)
      continue
    }
    if (RULE.test(line)) { box.append(el('hr')); level = 0; continue }
    if (line.includes('|') && rows[n + 1]?.includes('-') && DASHES.test(rows[n + 1]) && cells(line).length === cells(rows[n + 1]).length) {
      const from = n
      for (n += 2; n < rows.length && rows[n].includes('|') && rows[n].trim(); n++);
      box.append(table(rows.slice(from, n--), whole))
      continue
    }
    if (depth < 4 && /^\s{0,3}>/.test(line)) {
      const from = n
      while (n < rows.length && /^\s{0,3}>/.test(rows[n])) n++
      const quote = el('div', 'quote')
      quote.append(rich(rows.slice(from, n--).map(row => row.replace(/^\s{0,3}> ?/, '')).join('\n'), whole, depth + 1))
      box.append(quote)
      continue
    }
    const m = MARK.exec(line), title = m?.[2][0] === '#', inside = /^\s*/.exec(line)[0].replaceAll('\t', '    ').length
    const p = el('div', title ? 'title' : m ? 'point' : line.trim() ? 'line' : 'gap')
    if (m) level = title ? 0 : Math.min(4, inside >> 1)
    else if (line.trim() && !inside) level = 0
    if (m && !title) {
      const task = /^\[([ xX])\]\s+/.exec(m[3])
      if (task) m[3] = m[3].slice(task[0].length)
      p.append(el('span', '', task ? (task[1] === ' ' ? '☐' : '☑') : /\d/.test(m[2]) ? m[2] : '•'))
    }
    // Lo que sigue a un punto con su misma sangría es de ese punto
    const deep = m ? level : inside && level ? level + 1 : 0
    if (deep && p.className !== 'gap') p.style.marginLeft = deep * 16 + 'px'
    const words = m && !title ? p.appendChild(el('div')) : p
    words.append(...inline(m ? m[3] : line.trimStart(), whole))
    box.append(p)
  }
  return box
}
