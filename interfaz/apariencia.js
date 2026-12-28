'use strict'
/* Steerbar · la apariencia
   La trae un plugin, y el núcleo ha comprobado cada valor antes de que llegue aquí. Se le pone a la
   tarjeta y a la isla de al lado como variables, y skins.css las reparte por las piezas. */

let skin = null              // { id, plugin, print, rest, apps }. Sin ninguna, la de siempre
const worn = new WeakMap()   // la que lleva cada parte

/* `apps` tiene la de los agentes que llevan una suya, y `rest` la de los demás */
function wear(node, id) {
  const values = (skin && (skin.apps[id] ?? skin.rest)) || null, before = worn.get(node) ?? null
  if (values === before) return
  worn.set(node, values)
  for (const name in before) if (!values || !(name in values)) node.style.removeProperty('--' + name)
  for (const name in values) {
    const value = values[name], put = text => node.style.setProperty('--' + name, text)
    if (typeof value === 'string') { put(value); continue }
    put('none')
    pictureOf(skin.plugin, value.image, skin.print).then(picture => { if (picture && worn.get(node) === values) put(`url(${picture.url}) center/cover no-repeat`) })
  }
  node.classList.toggle('skinned', !!values)
}

/* Las imágenes de los plugins, ya bajadas. `print` cambia cuando cambia algo en su carpeta. */
const art = new Map()
function pictureOf(plugin, file, print) {
  const key = plugin + '/' + file, known = art.get(key)
  if (known?.print === print) return known.ready
  known?.ready.then(old => { if (old) URL.revokeObjectURL(old.url) })
  // Un dibujo hecho con `currentColor` se pinta del color que toque; los demás salen con los suyos
  const ready = downloadArt(plugin, file).then(async blob => blob && { url: URL.createObjectURL(blob), inked: /svg/.test(blob.type) && (await blob.text()).includes('currentColor') }).catch(() => null)
  art.set(key, { print, ready })
  return ready
}
