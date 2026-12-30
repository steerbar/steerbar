'use strict'
/* Steerbar · escribir en una página
   No hay ningún editor debajo. La persona escribe en la propia ventana, pero cada cambio se hace en las líneas
   (marcas.js) y se pinta desde ahí: lo que se ve y lo que acaba en el archivo son siempre lo mismo.
   Dónde se guarda lo decide el plugin. Aquí se le manda el texto un momento después de dejar de escribir, y al irse. */

const Editor = (() => {
  const paper = $('paper'), scroll = $('scroll'), keys = $('keys'), file = $('file')
  const SOON = 700, LATEST = 5000   // lo que se espera desde la última letra para guardar y, sin parar de escribir, lo que más
  const AGAIN = 5000                // si no se ha podido, cuándo se vuelve a probar
  const TOGETHER = 900              // lo tecleado más seguido que esto se deshace de una vez
  const PAST = 400                  // los pasos que se pueden deshacer
  const TICK = 25                   // lo que ocupa la casilla, delante de su línea (lienzo.css)
  const HEAVY = 5e6, KINDS = ['image/png', 'image/jpeg', 'image/gif', 'image/webp']

  let plugin = '', page = null      // { id, version }. Sin `id`, todavía no existe: nace al guardarla.
  let now = null                    // { lines, a, b, back }: las líneas y lo seleccionado. `back`, si se ha hecho hacia atrás.
  let drawn = []                    // lo que hay pintado: { line, num, node }
  let past = [], ahead = [], last = null
  let pen = null                    // { n, at, marks }: con lo que se escribirá ahí, si se ha elegido
  let composing = false             // el sistema está escribiendo por su cuenta: un acento, un emoji, chino
  let dirty = false, since = 0, timer = 0, saving = null, stuck = ''
  let leaving = false               // se está guardando para ir a otra cosa
  let choosing = false              // está abierto el cuadro de Windows para elegir una imagen

  /* ---------- Abrirla ---------- */

  function frame() {
    const x = pluginOf(plugin), who = emblem({ id: plugin, name: nameOf(plugin), icon: x?.pages?.icon, print: x?.print })
    $('who').style.setProperty('--own', x?.pages?.color || 'var(--coral)')
    stand('page', { of: plugin, name: nameOf(plugin), who })
    news()
  }

  /* Dice si se ha abierto. Sin `id` es una nueva, y se puede escribir ya: para eso se ha pedido. */
  async function start(of, id) {
    const mine = step, r = id ? await ask('page', { plugin: of, do: 'open', page: id }) : { ok: true, page: { id: '', version: '', text: '' } }
    if (mine !== step) return false
    plugin = of
    const good = r.ok && typeof r.page?.text === 'string'
    if (good) load(r.page)
    frame()
    if (!good) {
      $('page').hidden = true
      complain(r.reason || tr('canvas.notOpened'), [tr('canvas.retry'), () => turnTo({ kind: 'page', plugin: of, page: id })])
    }
    await order('show', { kind: 'page' })
    if (!good || mine !== step) return false
    scroll.scrollTop = 0
    if (!id) await grab()
    return true
  }

  function load({ id, version, text }) {
    page = { id, version: version ?? '' }
    const lines = text.trim() ? Marks.open(text) : [Marks.line('h1')]
    now = { lines, a: { n: 0, at: 0 }, b: { n: 0, at: 0 }, back: false }
    past = []; ahead = []; last = pen = null
    dirty = false
    stuck = ''
    draw()
  }

  /* Coge el foco. Solo se llama porque la persona quiere escribir. */
  async function grab() {
    await order('focus')
    paper.focus({ preventScroll: true })
    aim()
    light()
  }

  function forget() {
    clearTimeout(timer)
    page = now = null
    dirty = false
    for (const one of pictures.values()) one.then(url => url && URL.revokeObjectURL(url))
    pictures.clear()
    drawn = []
    paper.replaceChildren()
  }

  /* ---------- Guardarla ---------- */

  function touch() {
    dirty = true
    since ||= Date.now()
    tell('canvas.saving')
    clearTimeout(timer)
    timer = setTimeout(save, clamp(since + LATEST - Date.now(), 0, SOON))
  }
  const tell = id => { if (!$('page').hidden) $('state').textContent = id ? tr(id) : '' }
  const blank = () => !now.lines.some(l => l.is === 'rule' || l.runs.some(r => r.src || r.text.trim()))

  /* De una en una. Dice si ha quedado guardado todo. */
  async function save() {
    if (saving) return saving
    saving = push()
    try { return await saving } finally { saving = null }
  }
  async function push() {
    clearTimeout(timer)
    while (dirty) {
      dirty = false
      since = 0
      // Una nueva en la que no se ha escrito nada no se guarda
      if (!page.id && blank()) { tell(''); break }
      const r = await ask('page', { plugin, do: 'save', page: page.id, text: Marks.save(now.lines), version: page.version })
      if (!r.ok) {
        dirty = true
        stuck = r.status === 400 ? tr('canvas.long') : r.reason
        tell('canvas.unsaved')
        complain(stuck, [tr('canvas.retry'), save])
        timer = setTimeout(save, AGAIN)
        return false
      }
      const { id = page.id, version = '' } = r.page ?? {}, named = id !== page.id
      page = { id, version }
      if (named) { ask('moved', { show: { kind: 'page', plugin, page: id } }); news() }
      if (stuck) complain(stuck = '')
      if (r.notice) complain(explain(r.notice), [tr('canvas.fine'), () => complain('')])
      if (!dirty) tell('canvas.saved')
    }
    return true
  }

  /* Antes de ir a otra cosa. Si no se puede guardar, no se va: lo escrito está aquí, y la persona decide. `again` es
     volver a intentar irse. */
  async function leave(again) {
    if (!page) return true
    leaving = true
    const done = await save()
    leaving = false
    // Con dos clics seguidos se pide dos veces, y la otra ya se ha ido
    if (!page) return true
    if (!done) {
      clearTimeout(timer)
      complain(stuck, [tr('canvas.retry'), again], [tr('canvas.drop'), () => { dirty = false; again() }])
      await order('show', { kind: 'page' })
      return false
    }
    if (page.id) ask('page', { plugin, do: 'close', page: page.id })
    forget()
    return true
  }

  /* Si la que se pide es la que está abierta, basta con volver a ella: abrirla otra vez se llevaría el cursor y lo que
     se puede deshacer. */
  function stay({ kind, plugin: of, page: id }) {
    if (kind !== 'page' || !id || leaving || plugin !== of || page?.id !== id) return false
    // Se estaba mirando una de sus imágenes
    if ($('page').hidden) $('back').click()
    else order('show', { kind })
    return true
  }

  /* Ha cambiado la lista de los plugins, o el idioma */
  function news() {
    if (!page || $('page').hidden) return
    const home = homes.get(plugin), own = home?.pages.find(p => p.id === page.id)
    $('another').hidden = !home?.new
    $('another').title = $('another').ariaLabel = home?.new ?? ''
    $('remove').hidden = !page.id
    $('cut').hidden = !shell
    hints()
    if (stuck && home) save()
    // La han cambiado desde otro programa
    if (own && own.version !== page.version && !dirty && !saving && !composing) reread()
  }
  async function reread() {
    const mine = step, { id } = page, r = await ask('page', { plugin, do: 'open', page: id })
    if (!r.ok || typeof r.page?.text !== 'string' || mine !== step || dirty || saving || composing || page?.id !== id) return
    const before = now, lines = Marks.open(r.page.text), fit = ({ n, at }) => { const own = Math.min(n, lines.length - 1); return { n: own, at: Math.min(at, Marks.size(lines[own].runs)) } }
    page.version = r.page.version ?? ''
    if (Marks.save(lines) === Marks.save(before.lines)) return
    Pop.close()
    past.push(before)
    now = { lines, a: fit(before.a), b: fit(before.b), back: before.back }
    last = pen = null
    draw()
    aim()
  }

  $('another').onclick = () => turnTo({ kind: 'page', plugin, page: '' })
  $('remove').onclick = () => {
    const { title } = homes.get(plugin)?.pages.find(p => p.id === page.id) ?? {}
    const gone = async () => {
      const mine = step
      Pop.close()
      // Lo que se escribiera mientras tanto la haría volver
      $('page').inert = true
      await save()
      const r = await ask('page', { plugin, do: 'delete', page: page.id })
      $('page').inert = false
      if (mine !== step) return
      if (!r.ok) return complain(r.reason)
      forget()
      shut()
    }
    Pop.open($('remove'), [el('p', '', tr('canvas.deleteSure', { title: title || page.id })), row([tr('canvas.keep'), '', Pop.close], [tr('canvas.deleteNow'), 'main', gone])])
  }
  const row = (...all) => { const box = el('div', 'row'); box.append(...all.map(([text, cls, act]) => button(text, cls, act))); return box }

  /* ---------- Pintarla ---------- */

  /* Solo se toca lo que ha cambiado: una línea igual es el mismo objeto que antes */
  function draw() {
    const { lines } = now, nums = Marks.number(lines).map(x => x?.[0] ?? 0), grown = lines.length - drawn.length
    const same = (n, old) => drawn[old]?.line === lines[n] && drawn[old].num === nums[n]
    let head = 0, tail = 0
    while (head < lines.length && same(head, head)) head++
    while (tail < Math.min(lines.length, drawn.length) - head && same(lines.length - 1 - tail, drawn.length - 1 - tail)) tail++
    const old = drawn.slice(head, drawn.length - tail), after = drawn[drawn.length - tail]?.node ?? null
    const next = lines.slice(head, lines.length - tail).map((l, i) => {
      const node = old[i]?.node ?? paper.insertBefore(el('div', 'b'), after)
      fill(node, l, nums[head + i])
      return { line: l, num: nums[head + i], node }
    })
    for (const { node } of old.slice(next.length)) node.remove()
    drawn = [...drawn.slice(0, head), ...next, ...drawn.slice(drawn.length - tail)]
    if (grown || head < 2) hints()
  }

  const put = (data, name, value) => { if (value) { if (data[name] !== String(value)) data[name] = value } else delete data[name] }

  function fill(node, l, num) {
    put(node.dataset, 'is', l.is)
    put(node.dataset, 'deep', l.deep)
    put(node.dataset, 'num', num && num + (l.sign === ')' ? ')' : '.'))
    if (l.done) node.dataset.done = ''
    else delete node.dataset.done
    const runs = l.runs.length ? l.runs : [null]
    runs.forEach((r, i) => {
      const old = node.childNodes[i], made = piece(old, r)
      if (made === old) return
      if (old) old.replaceWith(made)
      else node.append(made)
    })
    while (node.childNodes.length > runs.length) node.lastChild.remove()
  }

  /* Un tramo. Si el que había sirve, se le cambian solo las letras distintas: así el corrector no lo repasa entero. */
  function piece(old, r) {
    if (!r) return old?.nodeName === 'BR' ? old : el('br')
    if (r.src) return old?.nodeName === 'IMG' && old.dataset.src === r.src ? old : drawing(r)
    const tag = r.to ? 'A' : 'SPAN', fits = old?.nodeName === tag && old.childNodes.length === 1 && old.firstChild.nodeType === 3
    const e = fits ? old : el(tag, '', r.text), text = e.firstChild
    put(e.dataset, 'marks', r.marks)
    put(e.dataset, 'to', r.to)
    if (text.data !== r.text) {
      const most = Math.min(text.length, r.text.length)
      let from = 0, end = 0
      while (from < most && text.data[from] === r.text[from]) from++
      while (end < most - from && text.data[text.length - 1 - end] === r.text[r.text.length - 1 - end]) end++
      text.replaceData(from, text.length - from - end, r.text.slice(from, r.text.length - end))
    }
    return e
  }

  /* Las imágenes que nombra el texto, ya pedidas */
  const pictures = new Map()
  function pictureOfPage(src) {
    if (!pictures.has(src)) pictures.set(src, fetchPicture('picture', { plugin, page: page.id, src }).then(blob => blob && URL.createObjectURL(blob)))
    return pictures.get(src)
  }
  function drawing({ src, alt }) {
    const e = el('img')
    e.dataset.src = src
    e.alt = alt || src
    pictureOfPage(src).then(url => {
      if (url) return e.src = url
      // Puede que vuelva: que se pueda pedir otra vez
      pictures.delete(src)
      e.classList.add('lost')
      e.title = tr('canvas.lost')
    })
    return e
  }

  /* Qué se puede escribir en una vacía */
  function hints() {
    for (const e of paper.querySelectorAll('[data-hint]')) delete e.dataset.hint
    const [first, second] = now.lines, bare = l => l && !l.runs.length
    if (bare(first) && (first.is === 'h1' || now.lines.length === 1)) drawn[0].node.dataset.hint = tr(first.is === 'h1' ? 'canvas.titleHint' : 'canvas.textHint')
    if (now.lines.length === 2 && bare(second) && second.is === 'text') drawn[1].node.dataset.hint = tr('canvas.textHint')
  }

  /* ---------- Dónde está el cursor ---------- */

  const long = node => node.nodeName === 'IMG' ? 1 : node.nodeName === 'BR' ? 0 : node.textContent.length

  /* De un sitio de la página a una línea y una letra */
  function spot(node, offset) {
    if (node === paper) {
      const n = Math.min(offset, drawn.length - 1)
      return { n, at: offset < drawn.length ? 0 : Marks.size(now.lines[n].runs) }
    }
    let own = node
    while (own.parentNode !== paper) own = own.parentNode
    const n = [...paper.childNodes].indexOf(own)
    if (node === own) return { n, at: [...own.childNodes].slice(0, offset).reduce((sum, x) => sum + long(x), 0) }
    let at = 0
    for (const child of own.childNodes) {
      if (child.contains(node)) return { n, at: at + (node.nodeType === 3 ? offset : offset ? long(child) : 0) }
      at += long(child)
    }
    return { n, at }
  }
  /* Y al revés */
  function point({ n, at }) {
    const own = drawn[n].node
    for (const [i, child] of [...own.childNodes].entries()) {
      const own_ = long(child)
      if (child.nodeName === 'BR' || (child.nodeName === 'IMG' && !at)) return [own, i]
      if (child.nodeName !== 'IMG' && at <= own_) return [child.firstChild, at]
      at -= own_
    }
    return [own, own.childNodes.length]
  }

  function between(from, to) {
    const back = to.n < from.n || (to.n === from.n && to.at < from.at)
    return { a: back ? to : from, b: back ? from : to, back }
  }
  /* Lee lo seleccionado. Si no se está escribiendo, sigue valiendo lo último: lo que diga la página será de antes. */
  function look() {
    const s = getSelection()
    if (composing || document.activeElement !== paper || !s.rangeCount || !paper.contains(s.anchorNode) || !paper.contains(s.focusNode)) return
    now = { lines: now.lines, ...between(spot(s.anchorNode, s.anchorOffset), spot(s.focusNode, s.focusOffset)) }
  }
  /* Y lo pone, si se está escribiendo */
  function aim() {
    if (document.activeElement !== paper) return
    const a = point(now.a), b = point(now.b)
    getSelection().setBaseAndExtent(...(now.back ? [...b, ...a] : [...a, ...b]))
  }
  /* Que se vea */
  function reveal() {
    const { n, at } = now.back ? now.a : now.b, [node, offset] = point({ n, at }), range = document.createRange()
    range.setStart(node, offset)
    const spot = range.getClientRects()[0] ?? drawn[n].node.getBoundingClientRect(), room = scroll.getBoundingClientRect()
    if (spot.bottom > room.bottom - 20) scroll.scrollTop += spot.bottom - room.bottom + 20
    else if (spot.top < room.top + 6) scroll.scrollTop += spot.top - room.top - 6
  }

  /* ---------- Cambiarla ---------- */

  /* `kind` es lo que se está haciendo. Lo mismo y seguido se deshace de una vez. */
  function change(next, kind = '') {
    if (!next) return
    const { lines, a, b } = next, t = performance.now(), goes = lines !== now.lines
    if (goes) {
      const on = kind && last?.kind === kind && t - last.t < TOGETHER && last.n === now.a.n && last.at === now.b.at
      if (!on) { past.push(now); if (past.length > PAST) past.shift() }
      ahead = []
    }
    now = { lines, a, b, back: false }
    last = { kind, t, n: a.n, at: b.at }
    pen = null
    if (goes) draw()
    aim()
    if (document.activeElement === paper) reveal()
    light()
    if (goes) touch()
  }
  function travel(from, to) {
    if (!from.length) return
    to.push(now)
    now = from.pop()
    last = pen = null
    draw()
    aim()
    reveal()
    light()
    touch()
  }
  const undo = () => travel(past, ahead), redo = () => travel(ahead, past)

  const ink = () => pen && pen.n === now.a.n && pen.at === now.a.at && !Marks.chosen(now) ? pen.marks : null

  function type(text) {
    // Primero sale lo tecleado y luego lo que significa: así, al deshacer, se queda con sus signos
    const begun = text === ' ' && !Marks.chosen(now) ? Marks.begin(now) : null
    change(Marks.type(now, text, ink()), 'type')
    if (begun) return change(begun)
    if (!/^[ *_`~=)]$/.test(text)) return
    const l = now.lines[now.a.n], done = Marks.finish(now, text)
    if (!done) return
    change(done)
    // Lo que venga detrás ya no lleva esa marca
    if (text !== ' ') pen = { n: now.a.n, at: now.a.at, marks: Marks.part(l.runs, 0, 1)[0]?.marks ?? '' }
  }

  function enter() {
    const done = Marks.finish(now, '')
    if (done) change(done)
    change(Marks.split(now))
  }

  function remove(e, forward) {
    const l = now.lines[now.a.n], { n, at } = now.a
    if (Marks.chosen(now)) return change(Marks.erase(now), 'erase')
    if (!forward && !at) return change(Marks.back(now))
    if (forward && at === Marks.size(l.runs)) return change(Marks.ahead(now))
    // Hasta dónde llega lo sabe el navegador: una letra, un emoji o una palabra
    const [range] = e.getTargetRanges(), ends = range && between(spot(range.startContainer, range.startOffset), spot(range.endContainer, range.endOffset))
    const from = !ends ? at - !forward : ends.a.n < n ? 0 : ends.a.at, to = !ends ? at + forward : ends.b.n > n ? Marks.size(l.runs) : ends.b.at
    change(Marks.erase({ lines: now.lines, a: { n, at: from }, b: { n, at: to } }), 'erase')
  }

  paper.addEventListener('beforeinput', e => {
    if (!now || composing || e.isComposing || e.inputType === 'insertCompositionText') return
    e.preventDefault()
    look()
    const how = e.inputType, text = e.data ?? e.dataTransfer?.getData('text/plain') ?? ''
    if (how === 'insertParagraph') return enter()
    if (how === 'insertLineBreak') return change(Marks.wrap(now))
    if (how === 'insertReplacementText') {
      const [range] = e.getTargetRanges()
      if (range) now = { lines: now.lines, ...between(spot(range.startContainer, range.startOffset), spot(range.endContainer, range.endOffset)) }
    }
    if (how.startsWith('insert')) return text && type(text)
    if (how.startsWith('delete')) return remove(e, how.endsWith('Forward'))
    if (how === 'historyUndo') return undo()
    if (how === 'historyRedo') redo()
  })

  /* Un acento, un emoji o el dictado de Windows los escribe el sistema en la página. Al acabar se lee lo que ha
     quedado, y vuelve a mandar lo de aquí. */
  paper.addEventListener('compositionstart', () => {
    look()
    if (Marks.chosen(now)) change(Marks.erase(now))
    composing = true
  })
  paper.addEventListener('compositionend', () => {
    const s = getSelection(), at = s.rangeCount && paper.contains(s.focusNode) ? spot(s.focusNode, s.focusOffset) : now.a, l = now.lines[at.n]
    composing = false
    const runs = []
    for (const child of drawn[at.n].node.childNodes) {
      const { marks = '', to = '', src } = child.dataset ?? {}
      if (src) runs.push(Marks.picture(src, child.alt === src ? '' : child.alt))
      else if (child.textContent) runs.push(child.nodeType === 3 ? Marks.run(child.data, ink() ?? runs.at(-1)?.marks ?? '') : Marks.run(child.textContent, marks, to))
    }
    // Lo que haya dejado en la página no es de fiar: esa línea se pinta de nuevo
    drawn[at.n].node.replaceChildren()
    drawn[at.n].line = null
    const lines = now.lines.with(at.n, { ...l, runs: Marks.glue(runs) })
    change({ lines, a: at, b: at }, 'type')
  })

  /* ---------- El teclado ---------- */

  const MARKS = { b: 'b', i: 'i', e: 'c' }

  function setMark(letter) {
    if (Marks.chosen(now)) { const { back } = now; change(Marks.mark(now, letter)); now.back = back; return aim() }
    const marks = ink() ?? Marks.marksOf(now)
    pen = { ...now.a, marks: marks.includes(letter) ? Marks.minus(marks, letter) : Marks.plus(marks, letter) }
    light()
  }

  let plain = false
  paper.addEventListener('keydown', e => {
    if (!now || composing || e.isComposing) return
    Pop.close()
    const name = e.key.toLowerCase(), ctrl = e.ctrlKey && !e.altKey, go = act => { e.preventDefault(); look(); act() }
    plain = ctrl && e.shiftKey && name === 'v'
    if (e.key === 'Escape') return paper.blur()
    if (e.key === 'Tab' && !ctrl && !e.altKey) return go(() => {
      const l = now.lines[now.a.n]
      if (Marks.LISTS.includes(l.is)) change(Marks.nest(now, e.shiftKey ? -1 : 1))
      else if (l.is === 'code' && !e.shiftKey) change(Marks.type(now, '  '))
    })
    if (e.altKey && !e.ctrlKey && (name === 'arrowup' || name === 'arrowdown')) return go(() => change(Marks.move(now, name === 'arrowup' ? -1 : 1)))
    if (!ctrl) return
    if (name === 'z') return go(e.shiftKey ? redo : undo)
    if (name === 'y') return go(redo)
    if (name === 's') return go(save)
    if (name === 'k') return go(askLink)
    if (MARKS[name] && !e.shiftKey) return go(() => setMark(MARKS[name]))
    if (name === 'x' && e.shiftKey) return go(() => setMark('s'))
    if (name === 'h' && e.shiftKey) return go(() => setMark('m'))
    if (name === 'enter') return go(() => {
      const { n } = now.a
      change(now.lines[n].is === 'task' ? Marks.check(now, n) : Marks.turn(now, 'task'))
    })
    // Lo que el navegador haría por su cuenta en una zona como esta
    if (name === 'u') e.preventDefault()
  })

  /* ---------- El ratón ---------- */

  /* La casilla no es una letra: es lo que hay delante de la línea */
  const tick = e => {
    const own = e.target.closest?.('.b[data-is=task]')
    return own && e.clientX < own.getBoundingClientRect().left + TICK ? drawn.findIndex(x => x.node === own) : -1
  }
  /* Marcar una casilla o mirar una imagen no es escribir: el foco se queda donde estaba */
  const looking = e => tick(e) >= 0 || (e.target.nodeName === 'IMG' && e.target.src)
  paper.addEventListener('pointerdown', e => { if (e.button !== 1 && !looking(e)) order('focus') })
  paper.addEventListener('mousedown', e => {
    if (e.button) return
    if (looking(e)) return e.preventDefault()
    if (e.detail !== 3) return
    // Tres clics cogen la línea. El navegador llegaría hasta la siguiente.
    e.preventDefault()
    look()
    const { n } = now.a
    now = { lines: now.lines, a: { n, at: 0 }, b: { n, at: Marks.size(now.lines[n].runs) }, back: false }
    aim()
  })
  paper.addEventListener('click', e => {
    const n = tick(e), link = e.target.closest('a')
    if (n >= 0) return change(Marks.check(now, n))
    if (e.target.nodeName === 'IMG' && e.target.src) return enlarge(e.target)
    if (!link || !getSelection().isCollapsed) return
    look()
    const bare = link.dataset.to === Marks.SELF, { to } = Marks.linkAt(now) ?? { to: bare ? link.textContent : link.dataset.to }, web = Marks.isWeb(to)
    if (e.ctrlKey && web) return openLink(to)
    // Una dirección escrita tal cual es un enlace por lo que pone: no hay nada que quitarle
    const off = bare ? [] : [[tr('canvas.linkOff'), '', () => { Pop.close(); change(Marks.link(now, '')) }]]
    // Lo que no es una web, como un archivo o un correo, desde aquí no se abre: se ve adónde va
    const open = web ? [[tr('canvas.linkOpen'), 'main', () => { Pop.close(); openLink(to) }]] : []
    Pop.open(link, [el('p', 'to', to), row(...off, [tr('canvas.linkEdit'), '', askLink], ...open)])
  })

  /* El foco es de quien lo tuviera antes: solo se coge mientras se escribe */
  const release = () => setTimeout(() => { if (!choosing && (!document.hasFocus() || !document.activeElement?.matches('#paper, .pop input'))) order('blur') })
  const writing = () => document.hasFocus() && document.activeElement === paper
  paper.addEventListener('blur', release)
  document.addEventListener('selectionchange', () => {
    if (!now || composing || document.activeElement !== paper) return
    look()
    light()
  })

  /* ---------- Los botones ---------- */

  /* La primera línea es el título de la página. Las demás son apartados. */
  const heading = () => now.a.n ? 'h2' : 'h1'

  function light() {
    const l = now.lines[now.a.n], marks = ink() ?? Marks.marksOf(now)
    for (const b of keys.querySelectorAll('[data-is]')) b.ariaPressed = String(b.dataset.is === 'h1' ? l.is[0] === 'h' : l.is === b.dataset.is)
    for (const b of keys.querySelectorAll('[data-mark]')) b.ariaPressed = String(marks.includes(b.dataset.mark))
    $('link').ariaPressed = String(!!Marks.linkAt(now))
  }
  keys.addEventListener('click', e => {
    const { is, mark } = e.target.closest('button')?.dataset ?? {}
    if (!is && !mark) return
    look()
    if (mark) return setMark(mark)
    const l = now.lines[now.a.n]
    change(Marks.turn(now, is !== 'h1' ? is : l.is[0] === 'h' ? l.is : heading()))
  })

  /* «steer.bar» vale igual que con todo delante. Lo que no es una web no se abre desde aquí. */
  function address(text) {
    text = text.trim()
    const whole = Marks.isWeb(text) ? text : /^[\p{L}\d-]+(\.[\p{L}\d-]+)+([/:?#]|$)/u.test(text) ? 'https://' + text : ''
    try { return whole && new URL(whole).hostname ? Marks.reach(whole) : '' } catch { return '' }
  }

  function askLink() {
    look()
    const { a, b } = now, own = Marks.linkAt(now), input = el('input'), bad = el('p', 'bad')
    const near = getSelection().rangeCount && paper.contains(getSelection().focusNode) ? getSelection().getRangeAt(0).getClientRects()[0] : null
    const done = async () => {
      const to = address(input.value)
      if (!to && input.value.trim()) { bad.textContent = tr('canvas.linkBad'); bad.hidden = false; return }
      Pop.close()
      await grab()
      if (to || own) change(Marks.link(now, to))
    }
    input.value = own?.to ?? ''
    input.placeholder = input.ariaLabel = tr('canvas.linkHint')
    input.spellcheck = false
    input.onkeydown = e => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); done() } }
    input.onblur = release
    bad.hidden = true
    Pop.open(near ?? $('link'), [input, bad, row([tr('canvas.linkPut'), 'main', done])], () => {
      if (document.activeElement !== input) return
      // Al volver, el navegador pondría el cursor al principio
      now = { lines: now.lines, a, b, back: false }
      paper.focus({ preventScroll: true })
      aim()
    })
    order('focus').then(() => { input.focus(); input.select() })
  }
  $('link').onclick = askLink

  /* ---------- Copiar y pegar ---------- */

  const copy = e => { look(); if (!Marks.chosen(now)) return false; e.preventDefault(); Clip.write(e.clipboardData, now); return true }
  paper.addEventListener('copy', copy)
  paper.addEventListener('cut', e => { if (copy(e)) change(Marks.erase(now)) })
  function take(from) {
    const { files, lines } = Clip.read(from, plain)
    plain = false
    if (files.length) return add(files)
    if (!lines.length) return
    // Una dirección encima de unas palabras las convierte en su enlace
    const [l] = lines, to = lines.length === 1 && l.is === 'text' && l.runs.length === 1 && l.runs[0].to === Marks.SELF ? l.runs[0].text : ''
    change(to && Marks.chosen(now) && now.a.n === now.b.n ? Marks.link(now, to) : Marks.put(now, lines))
  }
  paper.addEventListener('paste', e => { e.preventDefault(); look(); take(e.clipboardData) })
  paper.addEventListener('dragstart', e => e.preventDefault())
  $('page').addEventListener('dragover', e => { e.preventDefault(); e.dataTransfer.dropEffect = 'copy' })
  $('page').addEventListener('drop', e => {
    e.preventDefault()
    if (!now) return
    const at = document.caretPositionFromPoint?.(e.clientX, e.clientY)
    if (at && paper.contains(at.offsetNode)) { const where = spot(at.offsetNode, at.offset); now = { lines: now.lines, a: where, b: where, back: false }; aim() }
    take(e.dataTransfer)
  })

  /* ---------- Las imágenes ---------- */

  /* Un recorte llega sin comprimir, y una foto puede pasarse de lo que cabe */
  async function lighten(blob) {
    if (KINDS.includes(blob.type) && blob.size <= HEAVY) return blob
    const bitmap = await createImageBitmap(blob), sheet = el('canvas')
    for (let scale = 1; scale > .05; scale /= 1.5) {
      sheet.width = Math.max(1, Math.round(bitmap.width * scale))
      sheet.height = Math.max(1, Math.round(bitmap.height * scale))
      sheet.getContext('2d').drawImage(bitmap, 0, 0, sheet.width, sheet.height)
      for (const [kind, quality] of [['image/png'], ['image/webp', .92]]) {
        const made = await new Promise(done => sheet.toBlob(done, kind, quality))
        if (made && made.size <= HEAVY) return made
      }
    }
    throw new Error('No hay manera de que quepa')
  }

  /* Las deja en el plugin y las pone donde esté el cursor, cada una en su línea */
  async function add(blobs) {
    const mine = step
    for (const blob of blobs) {
      let r
      try {
        const ready = await lighten(blob)
        const answer = await fetch('/canvas/attach?' + new URLSearchParams({ plugin, page: page.id }), { method: 'POST', headers: { ...headers, 'content-type': ready.type }, body: ready })
        r = { ok: answer.ok, ready, ...await answer.json().catch(() => ({})) }
      } catch { r = {} }
      if (mine !== step || !now) return
      if (!r.ok || !r.src) return complain(explain(r.reason) || tr('canvas.photoBad'), [tr('canvas.fine'), () => complain('')])
      pictures.set(r.src, Promise.resolve(URL.createObjectURL(r.ready)))
      change(Marks.show(now, r.src))
    }
    if (document.activeElement !== paper) drawn[now.a.n].node.scrollIntoView({ block: 'nearest' })
  }

  /* El cuadro de Windows se queda con el foco y, al cerrarse, lo deja en esta ventana. Cogiéndolo antes se sabe de
     quién era, y si no se estaba escribiendo, vuelve a él. */
  $('photo').onclick = async () => {
    const was = writing(), done = () => { choosing = false; if (was && now) grab(); else order('blur') }
    look()
    choosing = true
    await order('focus')
    file.onchange = () => { done(); add([...file.files]); file.value = '' }
    file.oncancel = done
    file.click()
  }

  /* La ventana se quita de en medio, la persona elige una zona de la pantalla, y vuelve con ella */
  $('cut').onclick = async () => {
    const was = writing(), mine = step
    look()
    const r = await fetch('/canvas/cut', { method: 'POST', headers }).catch(() => null)
    if (mine !== step || !now) return
    if (r?.status === 200) await add([await r.blob()])
    else if (r?.status !== 204) complain(explain((await r?.json().catch(() => null))?.reason) || tr('canvas.photoBad'), [tr('canvas.fine'), () => complain('')])
    if (was) grab()
  }

  /* Una de la página, en grande. La flecha de arriba vuelve a lo escrito. */
  function enlarge(img) {
    const all = [...paper.querySelectorAll('img[src]')], top = scroll.scrollTop
    const back = async () => {
      Viewer.leave()
      frame()
      scroll.scrollTop = top
      await order('show', { kind: 'page' })
    }
    Viewer.start(all.map(one => ({ get: () => fetchPicture('picture', { plugin, page: page.id, src: one.dataset.src }), name: one.alt })), all.indexOf(img), { of: plugin, name: tr('canvas.picture'), back })
  }

  /* Una captura que se trae del visor va al final, en su propia línea */
  async function receive(of, id, blob) {
    step++
    Viewer.leave()
    if (!await start(of, id)) return
    ask('moved', { show: { kind: 'page', plugin: of, page: id } })
    const n = now.lines.length - 1, end = { n, at: Marks.size(now.lines[n].runs) }
    now = { lines: now.lines, a: end, b: end, back: false }
    aim()
    await add([blob])
    // En una nueva, lo que falta es el título
    if (!id && now) { now = { lines: now.lines, a: { n: 0, at: 0 }, b: { n: 0, at: 0 }, back: false }; aim() }
  }

  return { open: start, stay, leave, news, receive }
})()
