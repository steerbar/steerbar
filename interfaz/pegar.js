'use strict'
/* Steerbar · lo que se copia de una página y lo que se pega en ella
   De una web o de Word se quedan los títulos, las listas, los enlaces y la letra. Se lee en un documento aparte, que
   no ejecuta ni descarga nada, y de ahí no salen etiquetas: salen líneas (marcas.js). */

const Clip = (() => {
  const { line, run, LISTS, SELF } = Marks
  const BLOCKS = new Set('ADDRESS ARTICLE ASIDE BLOCKQUOTE BODY DD DETAILS DIV DL DT FIGCAPTION FIGURE FOOTER FORM H1 H2 H3 H4 H5 H6 HEADER LI MAIN NAV OL P SECTION SUMMARY TABLE TBODY TD TH THEAD TR UL'.split(' '))
  const NEVER = new Set('BUTTON HEAD IFRAME NOSCRIPT OBJECT SCRIPT SELECT STYLE SVG TEMPLATE TEXTAREA TITLE'.split(' '))
  const MARK = { B: 'b', STRONG: 'b', I: 'i', EM: 'i', S: 's', STRIKE: 's', DEL: 's', MARK: 'm', CODE: 'c', KBD: 'c', SAMP: 'c', TT: 'c' }

  function marksOf({ tagName, style }) {
    const { fontWeight, fontStyle, textDecorationLine: line } = style
    let marks = MARK[tagName] ?? ''
    // Google Docs lo mete todo en un <b> que dice que no es negrita
    if (fontWeight) marks = marks.replace('b', '') + (fontWeight === 'bold' || +fontWeight >= 600 ? 'b' : '')
    if (fontStyle === 'italic') marks += 'i'
    if (line?.includes('line-through')) marks += 's'
    return marks
  }

  /* ---------- De una página a líneas ---------- */

  function fromPage(html) {
    const lines = []
    let now = null      // la línea a medio llenar
    const start = here => {
      const { item } = here, more = item?.used
      now = more ? line('text', [], { deep: here.deep + 1 }) : line(here.is, [], { deep: here.deep, done: here.done })
      if (item) item.used = true
      // Entre dos párrafos, un hueco: en su página lo había
      if (here.apart && now.is === 'text' && !now.deep && lines.at(-1)?.is === 'text' && lines.at(-1).runs.length) lines.push(line())
      lines.push(now)
    }
    const write = (text, here) => {
      text = text.replace(/[\s\u00a0]+/g, ' ')
      if (!now && !text.trim()) return
      if (!now) { start(here); text = text.trimStart() }
      now.runs.push(run(text, here.is[0] === 'h' ? here.marks.replace('b', '') : here.marks, here.to))
    }
    const whole = (is, runs = [], more) => { now = null; lines.push(line(is, runs, more)) }

    function grid(table) {
      const rows = [...table.rows].map(row => [...row.cells].map(cell => cell.textContent.replace(/\s+/g, ' ').trim().replaceAll('|', '\\|')))
      if (table.querySelector('table') || !rows.length || rows.some(row => row.length < 2)) return false
      rows.forEach((row, n) => {
        whole('text', [run(`| ${row.join(' | ')} |`)])
        if (!n) whole('text', [run('|' + '---|'.repeat(row.length))])
      })
      return true
    }

    function walk(node, here) {
      for (const child of node.childNodes) {
        if (child.nodeType === 3) { write(child.data, here); continue }
        const tag = child.tagName?.toUpperCase()
        if (!tag || NEVER.has(tag) || child.hidden || child.style?.display === 'none') continue
        if (tag === 'BR') { now = null; continue }
        if (tag === 'HR') { whole('rule'); continue }
        if (tag === 'PRE') {
          const fence = { open: '```', close: '```' }
          for (const row of child.textContent.replace(/\n$/, '').split('\n')) whole('code', row ? [run(row)] : [], { fence })
          continue
        }
        if (tag === 'TABLE' && grid(child)) continue
        if (tag === 'INPUT') {
          if (child.type === 'checkbox' && here.item) { here.is = 'task'; here.done = child.checked }
          continue
        }
        const block = BLOCKS.has(tag), next = { ...here, marks: Marks.plus(here.marks, child.style ? marksOf(child) : '') }
        if (tag === 'A' && Marks.isWeb(child.getAttribute('href'))) next.to = Marks.reach(child.getAttribute('href').trim())
        if (tag === 'UL' || tag === 'OL') Object.assign(next, { list: tag === 'UL' ? 'point' : 'number', deep: here.list ? here.deep + 1 : 0 })
        else if (tag === 'LI') Object.assign(next, { is: here.list ?? 'point', list: here.list ?? 'point', item: { used: false }, done: false })
        else if (/^H[1-6]$/.test(tag)) next.is = tag.toLowerCase()
        else if (tag === 'BLOCKQUOTE') next.is = 'quote'
        if (tag === 'P') next.apart = !here.item
        if (block) now = null
        walk(child, next)
        if (block) now = null
      }
    }
    const { body } = new DOMParser().parseFromString(html, 'text/html')
    walk(body, { is: 'text', deep: 0, done: false, marks: '', to: '', list: null, item: null, apart: false })
    // Lo que es solo una dirección se queda en ella
    for (const l of lines) {
      l.runs = Marks.glue(l.runs.map(r => r.to && r.to === r.text ? { ...r, to: SELF } : r))
      const end = l.runs.at(-1)
      if (end && l.is !== 'code') l.runs = Marks.glue([...l.runs.slice(0, -1), { ...end, text: end.text.trimEnd() }])
    }
    return lines
  }

  /* ---------- Y de líneas a una página ---------- */

  const TAGS = { b: 'b', i: 'i', s: 's', m: 'mark', c: 'code' }

  function toPage(lines) {
    // Aparte: nada de esto entra en la ventana
    const doc = document.implementation.createHTMLDocument('')
    const make = (tag, into) => into.appendChild(doc.createElement(tag))
    const write = (runs, into) => {
      for (const r of runs) {
        if (r.src) continue
        let e = into
        if (r.to) { e = make('a', e); e.setAttribute('href', r.to === SELF ? r.text : r.to) }
        for (const mark of r.marks) e = make(TAGS[mark], e)
        e.append(r.text)
      }
    }
    let lists = [], code = null
    for (const l of lines) {
      if (l.is !== 'code') code = null
      if (LISTS.includes(l.is)) {
        const tag = l.is === 'number' ? 'ol' : 'ul'
        lists.length = Math.min(lists.length, l.deep + 1)
        if (lists.at(-1) && lists.length === l.deep + 1 && lists.at(-1).localName !== tag) lists.pop()
        while (lists.length <= l.deep) lists.push(make(tag, lists.at(-1)?.lastChild ?? doc.body))
        const item = make('li', lists.at(-1))
        if (l.is === 'task') item.append(l.done ? '☑ ' : '☐ ')
        write(l.runs, item)
        continue
      }
      if (l.deep && lists.length) { make('br', lists.at(-1).lastChild); write(l.runs, lists.at(-1).lastChild); continue }
      lists = []
      if (l.is === 'rule') make('hr', doc.body)
      else if (l.is === 'code') { code ? code.append('\n') : code = make('pre', doc.body); code.append(Marks.words(l.runs)) }
      else write(l.runs, make(l.is === 'text' ? 'p' : l.is === 'quote' ? 'blockquote' : l.is, doc.body))
    }
    return doc.body.innerHTML
  }

  /* ---------- El portapapeles ---------- */

  /* De una frase van sus palabras. De varias líneas, su Markdown: sin los signos, una lista dejaría de serlo. */
  function write(to, state) {
    const lines = Marks.clip(state)
    to.setData('text/plain', lines.length > 1 ? Marks.save(lines) : Marks.words(lines[0].runs))
    to.setData('text/html', toPage(lines))
  }

  /* Lo que trae: imágenes o líneas. Con `plain`, sus letras y nada más. */
  function read(from, plain) {
    const text = from.getData('text/plain').replace(/^\n+|\n+$/g, ''), html = plain ? '' : from.getData('text/html')
    const lines = html ? fromPage(html) : []
    // Si no trae nada que merezca la pena, su texto: guarda las sangrías, y puede ser Markdown
    if (lines.some(l => l.is !== 'text' || l.runs.some(r => r.marks || r.to))) return { files: [], lines }
    const files = [...from.files].filter(file => file.type.startsWith('image/'))
    if (files.length) return { files, lines: [] }
    if (!text) return { files, lines }
    return { files, lines: plain ? text.split(/\r\n|\r|\n/).map(row => line('text', Marks.glue([run(row)]))) : Marks.open(text) }
  }

  return { read, write, fromPage, toPage }
})()
