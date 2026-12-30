'use strict'
/* Steerbar · una imagen en grande
   Las capturas de una conversación, o las imágenes de una nota. La rueda la acerca, arrastrando se mueve y con dos
   clics se ve a su tamaño. Nunca coge el foco: se mira sin dejar de hacer lo que se estuviera haciendo. */

const Viewer = (() => {
  const view = $('view'), picture = $('picture')
  const CLOSEST = 8         // hasta cuántos píxeles de la pantalla puede ocupar cada uno de la imagen
  const LATEST = 6          // las páginas de cada plugin que se ofrecen para llevársela

  let list = []             // { get, at }: cómo se consigue cada una y cuándo se hizo
  let now = -1, to = -1     // la que se ve y, mientras llega la de al lado, a cuál se va
  let turn = 0
  let size = [1, 1]         // lo que mide, en sus píxeles
  let k = 1, x = 0, y = 0   // cuánto se ve de grande y dónde está
  let whole = 1             // con lo que cabe entera

  /* Un píxel suyo por cada uno de la pantalla */
  const real = () => 1 / devicePixelRatio

  /* ---------- Cuál ---------- */

  function start(all, at, stands) {
    list = all
    now = -1
    stand('view', stands)
    go(at)
  }

  /* Las que ha hecho un agente */
  function shots({ images, at, app }) {
    start(images.map(({ id, at }) => ({ at, get: () => fetchPicture('image/' + encodeURIComponent(id)) })), at, { of: app, name: tr('shots.one') })
  }

  /* `next` es la de al lado. Se trae antes de enseñarla, y así una no se borra para que salga la otra. */
  async function go(next) {
    if (!list[next]) return
    const mine = ++turn, one = list[to = next]
    one.blob ??= one.get()
    const blob = await one.blob, url = blob && URL.createObjectURL(blob), probe = new Image()
    if (url) probe.src = url
    const good = !!url && await new Promise(done => { probe.onload = () => done(true); probe.onerror = () => done(false) })
    if (mine !== turn) return url && URL.revokeObjectURL(url)
    drop()
    now = next
    // Las demás se vuelven a pedir: guardarlas todas sería mucha memoria
    list.forEach((other, n) => { if (Math.abs(n - now) > 1) delete other.blob })
    size = good ? [probe.naturalWidth, probe.naturalHeight] : [640, 360]
    if (good) picture.src = url
    else view.append(el('p', '', tr('canvas.gone')))
    picture.alt = one.name ?? tr('shots.one')
    news()
    await order('show', { kind: 'shots', width: size[0], height: size[1], bar: $('bar').offsetHeight })
    if (mine !== turn) return
    fit()
    const after = list[now + 1]
    if (after) after.blob ??= after.get()
  }

  /* Lo que dice arriba */
  function news() {
    if (view.hidden || now < 0) return
    const { at } = list[now], many = list.length > 1
    $('state').textContent = [many && tr('canvas.count', { index: now + 1, count: list.length }), at && new Date(at).toLocaleTimeString(locale, { hour: '2-digit', minute: '2-digit' })].filter(Boolean).join(' · ')
    $('before').disabled = !now
    $('after').disabled = now === list.length - 1
    const places = targets()
    $('take').hidden = !places.length || !picture.src || !$('back').hidden
    if (places.length) $('take').title = $('take').ariaLabel = tr('canvas.take', { name: nameOf(places[0].plugin) })
  }

  function drop() {
    if (picture.src) URL.revokeObjectURL(picture.src)
    picture.removeAttribute('src')
    view.querySelector('p')?.remove()
  }

  function leave() {
    turn++
    drop()
    list = []
    now = -1
  }

  /* ---------- De cerca y de lejos ---------- */

  function put() {
    const room = [view.clientWidth, view.clientHeight], [w, h] = size.map(side => side * k)
    // Si cabe, en medio. Si no, que sus bordes no se despeguen de los de la ventana.
    const rest = (at, long, room) => long <= room ? (room - long) / 2 : clamp(at, room - long, 0)
    x = rest(x, w, room[0])
    y = rest(y, h, room[1])
    picture.style.transform = `translate(${x}px,${y}px) scale(${k})`
    picture.classList.toggle('crisp', k / real() >= 3)
    view.classList.toggle('near', w > room[0] + 1 || h > room[1] + 1)
    $('zoom').textContent = tr('canvas.percent', { value: Math.round(k / real() * 100) })
  }

  function fit() {
    k = whole = Math.min(view.clientWidth / size[0], view.clientHeight / size[1], real())
    put()
  }

  /* `at` es el punto que no se mueve: el que hay debajo del ratón */
  function zoom(to, at = [view.clientWidth / 2, view.clientHeight / 2]) {
    const next = clamp(to, whole, CLOSEST * real())
    x = at[0] - (at[0] - x) * next / k
    y = at[1] - (at[1] - y) * next / k
    k = next
    put()
  }

  const inside = e => { const box = view.getBoundingClientRect(); return [e.clientX - box.left, e.clientY - box.top] }
  /* Entera o a su tamaño. Si entera ya está a su tamaño, el doble. */
  const flip = at => k > whole * 1.001 ? fit() : zoom(whole < real() * .999 ? real() : 2 * real(), at)

  new ResizeObserver(() => {
    if (view.hidden || !picture.src) return
    const was = k > whole * 1.001
    whole = Math.min(view.clientWidth / size[0], view.clientHeight / size[1], real())
    if (was) { k = Math.max(k, whole); put() } else fit()
  }).observe(view)

  view.addEventListener('wheel', e => {
    e.preventDefault()
    if (picture.src) zoom(k * Math.exp(-e.deltaY * (e.deltaMode ? 16 : 1) * .0017), inside(e))
  }, { passive: false })
  view.addEventListener('dblclick', e => { if (picture.src && !e.target.closest('button')) flip(inside(e)) })
  view.addEventListener('pointerdown', e => {
    if (e.button || e.target.closest('button')) return
    // Entera no hay adónde moverla: se mueve la ventana
    if (!view.classList.contains('near')) return hold(e)
    const from = [e.clientX - x, e.clientY - y]
    const move = e => { x = e.clientX - from[0]; y = e.clientY - from[1]; put() }
    view.setPointerCapture(e.pointerId)
    view.addEventListener('pointermove', move)
    view.addEventListener('lostpointercapture', () => view.removeEventListener('pointermove', move), { once: true })
  })
  $('zoom').onclick = () => flip()
  $('before').onclick = () => go(to - 1)
  $('after').onclick = () => go(to + 1)
  document.addEventListener('keydown', e => {
    if (view.hidden || e.ctrlKey || e.altKey) return
    const act = { ArrowLeft: () => go(to - 1), ArrowRight: () => go(to + 1), '+': () => zoom(k * 1.25), '-': () => zoom(k / 1.25), 0: fit, Escape: () => $('back').hidden ? shut() : $('back').click() }[e.key]
    if (!act) return
    e.preventDefault()
    act()
  })

  /* ---------- Llevársela a una página ---------- */

  const targets = () => [...homes.values()].filter(home => home.new)

  $('take').onclick = () => {
    const take = (plugin, page) => async () => {
      const blob = await list[now].blob
      Pop.close()
      if (blob) Editor.receive(plugin, page, blob)
    }
    const all = targets()
    Pop.open($('take'), all.flatMap(({ plugin, new: fresh, pages }) => [
      el('h2', '', all.length > 1 ? nameOf(plugin) : tr('canvas.take', { name: nameOf(plugin) })),
      button(fresh, 'item', take(plugin, '')),
      ...pages.slice(0, LATEST).map(page => button(page.title || page.id, 'item', take(plugin, page.id))),
    ]))
  }

  return { shots, start, news, leave }
})()
