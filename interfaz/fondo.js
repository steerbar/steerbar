'use strict'
/* Steerbar · el fondo
   Un plugin puede pintar detrás de la tarjeta, en una ventana suya. Aquí se le dice dónde está cada
   pieza. La tarjeta solo transparenta mientras él contesta que ya se ve: si falla, queda como siempre. */

const Backdrop = (() => {
  const FOLLOW = 16      // mientras algo se mueve
  const RENEW = 500      // quieta, para que ninguno de los dos crea que el otro se ha ido
  const LOST = 2000      // sin noticias, se da por perdido
  let timer = 0, lost = 0, busy = false, again = false, last = '', at = 0, refused = false

  /* La apariencia puesta, si es de un plugin que pinta detrás y está en marcha */
  function chosen() {
    const x = shell && skin && pluginOf(skin.plugin)
    return x?.backdrop && x.state === 'on' && !x.changed ? skinNow() : ''
  }

  /* Cada pieza donde se la ve ahora mismo, aunque vaya de camino, y en píxeles de la pantalla */
  function pieces() {
    if (stage.hidden || document.hidden || !stage.classList.contains('skinned')) return []
    const all = [], clear = getComputedStyle(stage).opacity, px = v => Math.round(v * devicePixelRatio)
    const add = (part, node, { left, top, right, bottom } = node.getBoundingClientRect(), look = getComputedStyle(node)) => {
      const opacity = Math.round(getComputedStyle(node).opacity * clear * 100) / 100, x = px(left), y = px(top)
      if (opacity && right > left && bottom > top) all.push({ part, x, y, width: px(right) - x, height: px(bottom) - y, radius: px(parseFloat(look.borderTopLeftRadius)), opacity })
    }
    // El papel son tres trozos, y al crecer se mueven ellos y no la tarjeta
    const paper = [...core.querySelector('.paper').children], [lid, , rim] = paper.map(e => e.getBoundingClientRect())
    add('card', core, { left: lid.left, top: lid.top, right: lid.right, bottom: rim.bottom }, getComputedStyle(paper[0]))
    const rail = $('rail'), back = getComputedStyle(rail, '::after'), r = rail.getBoundingClientRect(), [x = 0, y = 0] = back.translate.split(' ').map(v => parseFloat(v) || 0)
    add('rail', rail, { left: r.left + x, top: r.top + y, right: r.right + x, bottom: r.bottom + y }, back)
    if (panel) add('panel', detail)
    add('bar', $('lower'))
    for (const tab of $('tabs').querySelectorAll('.tab,#approvals,#others,#add')) add('tab', tab)
    return all
  }

  /* Si alguna va de camino. Lo que gira sin parar no cuenta: no cambia nada de sitio. */
  const moving = () => stage.classList.contains('travelling') || stage.getAnimations({ subtree: true }).some(({ playState, effect }) =>
    playState === 'running' && effect.target?.matches('.stage,.paper i,.rail,.lower,.detail,.tabs>*') && effect.getComputedTiming().endTime !== Infinity)

  function seen(yes) {
    clearTimeout(lost)
    stage.classList.toggle('backdrop', yes)
    if (yes) lost = setTimeout(seen, LOST, false)
  }

  /* No puede pintar mientras la tarjeta salga en las capturas, y eso se cuenta en Aspecto */
  function refuse(yes) {
    if (refused === yes) return
    refused = yes
    refresh()
  }

  /* La tarjeta ha podido cambiar de sitio, de tamaño o de apariencia */
  function sync() {
    if (!chosen()) { clearTimeout(timer); return seen(false) }
    if (busy) { again = true; return }
    clearTimeout(timer)
    timer = setTimeout(tell)
  }

  async function tell() {
    const which = chosen()
    if (!which) return seen(false)
    const all = pieces(), text = JSON.stringify([which, all]), now = performance.now()
    again = false
    // Con decirle una vez que está escondida, basta
    if (text !== last || all.length && now - at >= RENEW) {
      last = text
      at = now
      busy = true
      const r = await api('/ui/shell', { action: 'backdrop', chosen: which, pieces: all })
      busy = false
      seen(!!r.ready && which === chosen())
      refuse(!!r.refused)
    }
    // Escondida no hay nada que contar hasta que vuelva
    if (all.length || again) timer = setTimeout(tell, again || moving() ? FOLLOW : RENEW)
  }

  document.addEventListener('visibilitychange', sync)
  return { sync, refused: () => refused }
})()
