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

const INLINE = /(`+)(.+?)\1|\*\*(.+?)\*\*|(?<![\w*])\*(?!\s)([^*\n]+?)\*(?![\w*])|\[([^\]\n]+)\]\([^()\s]+\)/g

function inline(text) {
  const out = []
  let at = 0
  for (const m of text.matchAll(INLINE)) {
    const [all, , code, bold, italic, link] = m
    out.push(text.slice(at, m.index))
    if (code) out.push(el('code', '', code))
    else {
      const e = el(bold ? 'b' : italic ? 'i' : 'u')
      e.append(...inline(bold ?? italic ?? link))
      out.push(e)
    }
    at = m.index + all.length
  }
  return [...out, text.slice(at)]
}

function rich(text) {
  const box = document.createDocumentFragment()
  let fence = null
  for (const line of text.trim().split('\n')) {
    if (/^\s*```/.test(line)) { fence = fence ? null : box.appendChild(el('pre')); continue }
    if (fence) { fence.append(line + '\n'); continue }
    const m = /^\s*(#{1,6}|[-*+]|\d+[.)])\s+(.*)$/.exec(line), title = m?.[1][0] === '#'
    const p = el('div', title ? 'title' : m ? 'point' : line.trim() ? 'line' : 'gap')
    if (m && !title) p.append(el('span', '', /\d/.test(m[1]) ? m[1] : '•'))
    const words = m && !title ? p.appendChild(el('div')) : p
    words.append(...inline(m ? m[2] : line))
    box.append(p)
  }
  return box
}
