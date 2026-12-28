// Saca del núcleo de verdad los datos de los plugins para la página de muestra (interfaz/demo.js):
// los agentes, sus dibujos y cada apariencia con todos sus valores. Hay que volver a pasarlo si
// cambian los plugins que vienen con Steerbar o lo que puede cambiar una apariencia.
//
//   node plugins/montar.mjs && node pruebas/muestra.mjs
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { montar } from './banco.mjs'

const RAIZ = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const listos = path.resolve(process.argv[2] ?? path.join(RAIZ, 'plugins/listos'))
const banco = await montar({ guiones: () => [], plugin: false })
try {
  const programas = fs.readdirSync(listos).filter(id => JSON.parse(fs.readFileSync(path.join(listos, id, 'steerbar.json'), 'utf8')).run)
  fs.mkdirSync(banco.datos, { recursive: true })
  fs.cpSync(listos, path.join(banco.datos, 'plugins'), { recursive: true })
  // Las de casa son oscuras: con una clara se ve que la tarjeta también lo aguanta
  fs.cpSync(path.join(RAIZ, 'plugins/ejemplos/papel-claro'), path.join(banco.datos, 'plugins/papel-claro'), { recursive: true })
  fs.writeFileSync(path.join(banco.datos, 'plugins.json'), JSON.stringify({ on: Object.fromEntries(programas.map(id => [id, ''])) }))
  const hud = await banco.abrirHud()
  // Cada uno sale encendido cuando su programa ha saludado
  let addons = hud.historia[0].addons
  await hud.hasta(h => {
    addons = h.historia.findLast(m => m.addons)?.addons
    return programas.every(id => addons.all.find(x => x.id === id)?.state === 'on')
  }, 'los plugins encendidos')
  const skins = {}, art = {}
  for (const id of ['steerbar/clara', ...addons.all.flatMap(x => x.skins.map(s => x.id + '/' + s.id))]) {
    const r = await hud.pedir('/ui/addons', { action: 'skin', id })
    skins[id] = { ...r.skin, print: '' }
  }
  for (const { id, icon } of addons.agents) if (icon) art[id + '/' + icon] = await (await fetch(`${hud.origin}/ui/addon/${id}/${icon}`, { headers: { authorization: 'Bearer ' + hud.clave } })).text()
  const plano = lista => lista.map(x => ({ ...x, print: '' }))
  const datos = { agents: plano(addons.agents), all: plano(addons.all), skins, art }
  fs.writeFileSync(path.join(RAIZ, 'interfaz/demo-datos.js'), "'use strict'\n/* Los plugins de la página de muestra. Lo escribe pruebas/muestra.mjs: no se cambia a mano. */\nconst SAMPLE = " + JSON.stringify(datos, null, 1) + '\n')
  console.log('Hecho:', datos.agents.map(a => a.name).join(', '), '·', Object.keys(skins).length, 'apariencias')
} finally {
  await banco.desmontar()
}
