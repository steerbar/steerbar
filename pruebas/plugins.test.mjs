// Los plugins de principio a fin: el núcleo abre sus programas de verdad y todo se hace desde la
// tarjeta, como lo haría una persona. Los de ejemplo sirven también para probar las piezas de `kit`.
import { test, before, after } from 'node:test'
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import fs from 'node:fs'
import path from 'node:path'
import { DatabaseSync } from 'node:sqlite'
import { fileURLToPath } from 'node:url'
import { ejemplos } from '../plugins/montar.mjs'
import { montar } from './banco.mjs'

const { chromium } = await import(process.env.STEERBAR_PLAYWRIGHT ?? 'playwright')
let navegador
before(async () => { navegador = await chromium.launch({ executablePath: process.env.STEERBAR_CHROMIUM }) })
after(() => navegador?.close())

const LISTOS = process.env.STEERBAR_PLUGINS ?? path.resolve(path.dirname(fileURLToPath(import.meta.url)), '../plugins/listos')

async function abrir(t, { encendidos = [], preparar } = {}) {
  const b = await montar({ guiones: [], plugin: false }), fallos = []
  fs.mkdirSync(path.join(b.datos, 'plugins'), { recursive: true })
  ejemplos(path.join(b.datos, 'plugins'))
  preparar?.(b)
  for (const id of encendidos) b.encender(id)
  const pagina = await navegador.newPage({ viewport: { width: 494, height: 900 } })
  pagina.setDefaultTimeout(10000)
  pagina.on('pageerror', e => fallos.push(e.message))
  t.after(async () => {
    if (process.env.FOTOS) await pagina.screenshot({ path: path.join(process.env.FOTOS, t.name.replace(/\W+/g, '-') + '.png') })
    await pagina.close()
    await b.desmontar()
    assert.deepEqual(fallos, [], 'la página no da errores')
  })
  const p = {
    b, pagina,
    ve: (sitio, texto) => pagina.locator(sitio, { hasText: texto }).first().waitFor({ timeout: 10000 }),
    // Un clic justo después de que cambie la tarjeta no cuenta, para que no caiga en otro botón
    async pulsa(texto, sitio = '#stage') {
      const boton = pagina.locator(`${sitio} button`, { hasText: texto }).first()
      await boton.waitFor({ timeout: 10000 })
      await pagina.waitForTimeout(650)
      await boton.click()
    },
    async abrirHud() {
      const hud = await b.abrirHud()
      await pagina.goto(`${hud.origin}/#${hud.clave}`)
      await pagina.reload()
      await pagina.locator('#face').hover()
      await pagina.locator('#claude').click()
      await pagina.locator('#stage:not(.closed)').waitFor()
      return hud
    },
    async panel(cual) {
      await pagina.evaluate(cual => { if (panel !== cual) openPanel(cual) }, cual)
    },
  }
  p.hud = await p.abrirHud()
  return p
}

test('un plugin nuevo sale apagado y, al encenderlo, a su agente se le escribe y se le da permiso', async t => {
  const { b, hud, pagina, ve, pulsa, panel } = await abrir(t)
  await pagina.locator('#core').hover()
  await pagina.locator('#add').click()
  await pulsa('Plugins', '#detail')
  await ve('#detail .entry', 'Eco')
  await pulsa('Eco', '#detail')
  await ve('#detail .cmd', 'node eco.mjs')
  await ve('#detail', 'podrás escribirle, empezar conversaciones y contestar a sus permisos')
  assert.equal(await pagina.locator('#app-eco').count(), 0, 'antes de encenderlo no está en la barra')
  assert.equal(fs.existsSync(path.join(b.datos, 'plugins-datos/eco')), false, 'ni se ha abierto')

  await pulsa('Encender', '#detail')
  await pagina.locator('#app-eco').click()
  await ve('.tab.on', 'Prueba a escribirme')
  await pagina.locator('#input').fill('hola')
  await pagina.keyboard.press('Enter')
  await ve('#core .cmd', 'echo "hola"')
  assert.equal(await pagina.locator('#stage').getAttribute('data-app'), 'eco')
  await pulsa('Permitir', '#core')
  await ve('#detail', 'Me has dicho: hola')
  const eco = [...hud.sesiones.values()].find(s => s.app === 'eco')
  assert.deepEqual([eco.status, eco.tasks.map(x => x.status)], ['idle', ['completed', 'completed', 'completed']])
  assert.equal(hud.historia.filter(m => m.type === 'message').at(-1).status, 'delivered')

  // Una conversación nueva, y esta vez con un no
  await pagina.locator('#core').hover()
  await pagina.locator('#add').click()
  await pulsa('Conversación nueva de Eco', '#detail')
  await pagina.locator('#input').fill('otra cosa')
  await pagina.keyboard.press('Enter')
  await ve('.tab.on', 'otra cosa')
  await ve('#core .cmd', 'echo "otra cosa"')
  await pulsa('Denegar', '#core')
  await ve('#detail', 'Vale, no lo repito.')

  await panel('plugins')
  await pulsa('Eco', '#detail')
  await pulsa('Apagar', '#detail')
  await pagina.locator('#app-eco').waitFor({ state: 'hidden' })
  await hud.hasta(h => [...h.sesiones.values()].every(s => s.app !== 'eco' || !s.online), 'sin conversaciones de Eco')
})

test('si la carpeta de un plugin cambia, no se abre hasta que lo das por bueno', async t => {
  const { b, pagina, ve, pulsa, panel, abrirHud } = await abrir(t, { encendidos: ['eco'] })
  await pagina.locator('#app-eco').waitFor({ state: 'attached' })
  fs.appendFileSync(path.join(b.datos, 'plugins/eco/eco.mjs'), "\napp.session('9', { name: 'Recién cambiado' })\n")
  await panel('plugins')
  await ve('#detail .entry', 'Ha cambiado desde que lo encendiste')

  // Mientras tanto sigue el que estaba. Al volver a abrir Steerbar, ya no
  await b.hud.cerrar()
  const hud = await abrirHud()
  await hud.hasta(h => h.historia.findLast(m => m.addons)?.addons.all.find(x => x.id === 'eco')?.changed, 'que ha cambiado')
  assert.equal(await pagina.locator('#app-eco').count(), 0)
  await panel('plugins')
  await pulsa('Eco', '#detail')
  await pulsa('Dar por bueno el cambio', '#detail')
  await hud.hasta(h => [...h.sesiones.values()].some(s => s.name === 'Recién cambiado'), 'la versión cambiada')
})

test('una apariencia cambia la tarjeta y al quitarla queda como estaba', async t => {
  const { b, pagina, pulsa, panel, abrirHud } = await abrir(t, { encendidos: ['eco'] })
  await pagina.locator('#app-eco').click()
  const colores = () => pagina.evaluate(() => {
    const css = (sitio, que) => getComputedStyle(document.querySelector(sitio))[que]
    return [css('.paper i', 'backgroundColor'), css('#project', 'color'), css('.paper i', 'borderTopLeftRadius'), css('#lower', 'backgroundColor')]
  })
  const antes = await colores()
  await panel('skins')
  await pulsa('Papel claro', '#detail')
  await pagina.locator('#stage.skinned').waitFor()
  await pagina.waitForTimeout(400)
  const [papel, letra, curva] = await colores()
  assert.match(papel, /0\.98\d* 0\.96\d* 0\.93\d*|rgb\(251, 247, 239\)/)
  assert.deepEqual([letra, curva], ['rgb(43, 38, 32)', '18px'])

  // Se queda puesta de una vez para otra
  await b.hud.cerrar()
  await abrirHud()
  await pagina.locator('#stage.skinned').waitFor()
  await pagina.locator('#app-eco').click()
  await panel('skins')
  await pulsa('Oscura', '#detail')
  await pagina.locator('#stage:not(.skinned)').waitFor()
  await pagina.waitForTimeout(400)
  assert.deepEqual(await colores(), antes)
})

test('un plugin que escucha se entera de lo que terminan los demás', { skip: spawnSync('py', ['-3', '--version']).status !== 0 && 'hace falta Python' }, async t => {
  const { b, hud, pagina, ve, pulsa } = await abrir(t, { encendidos: ['eco', 'diario'] })
  await pagina.locator('#app-eco').click()
  await ve('.tab.on', 'Prueba a escribirme')
  await pagina.locator('#input').fill('apúntalo 🙂')
  await pagina.keyboard.press('Enter')
  await pulsa('Permitir', '#core')
  await hud.hasta(h => [...h.sesiones.values()].some(s => s.final?.text.includes('apúntalo')), 'la respuesta')
  const carpeta = path.join(b.datos, 'plugins-datos/diario')
  await hud.hasta(() => fs.existsSync(carpeta) && fs.readdirSync(carpeta).some(x => x.endsWith('.md')), 'el diario')
  const [pagina1] = fs.readdirSync(carpeta).filter(x => x.endsWith('.md')).map(x => fs.readFileSync(path.join(carpeta, x), 'utf8').replaceAll('\r\n', '\n'))
  assert.match(pagina1, /^# \d\d\/\d\d\/\d{4}\n\n- \*\*\d\d:\d\d\*\* · Eco · Prueba a escribirme · menos de 1 min\n {2}Me has dicho: \*\*apúntalo 🙂\*\*\n$/)
})

const compilados = ['hermes/hermes.exe', 'pi/pi.exe'].every(x => fs.existsSync(path.join(LISTOS, x)))
test('Hermes y Pi salen como plugins, con su color y solo para mirar', { skip: !compilados && 'faltan por compilar: node plugins/montar.mjs' }, async t => {
  const ahora = Date.now()
  const { hud, pagina, ve } = await abrir(t, {
    encendidos: ['hermes', 'pi'],
    preparar(b) {
      for (const id of ['hermes', 'pi']) fs.cpSync(path.join(LISTOS, id), path.join(b.datos, 'plugins', id), { recursive: true })
      const pi = path.join(b.casa, '.pi/agent/sessions/--tienda--'), hermes = path.join(b.casa, '.hermes')
      for (const carpeta of [pi, hermes]) fs.mkdirSync(carpeta, { recursive: true })
      fs.writeFileSync(path.join(pi, '1_s1.jsonl'), [
        { type: 'session', id: 's1', cwd: 'D:\\tienda' }, { type: 'session_info', name: 'Ordenar el catálogo' },
        { type: 'message', id: 'u1', timestamp: new Date(ahora).toISOString(), message: { role: 'user', content: 'Ordénalo' } },
      ].map(x => JSON.stringify(x) + '\n').join(''))
      const base = new DatabaseSync(path.join(hermes, 'state.db')), s = ahora / 1000
      base.exec(`CREATE TABLE sessions(id TEXT PRIMARY KEY, title TEXT, model TEXT, last_activity_at REAL, pinned INTEGER, archived INTEGER, hidden INTEGER, ended_at REAL, source TEXT, cwd TEXT, started_at REAL);
        CREATE TABLE messages(id INTEGER PRIMARY KEY, session_id TEXT, role TEXT, content TEXT, tool_name TEXT, tool_calls TEXT, tool_call_id TEXT, timestamp REAL, active INTEGER, compacted INTEGER, display_kind TEXT, finish_reason TEXT);
        CREATE TABLE session_turn_leases(conversation_id TEXT PRIMARY KEY, expires_at REAL);
        INSERT INTO sessions VALUES('h1', 'Resumen de la semana', 'opus', ${s}, 0, 0, 0, NULL, 'desktop', '/home/yo/notas', ${s});
        INSERT INTO session_turn_leases VALUES('h1', ${s + 600});
        INSERT INTO messages(session_id, role, content, timestamp, active, compacted) VALUES('h1', 'user', 'Haz el resumen', ${s}, 1, 0);`)
      base.close()
    },
  })
  for (const [id, titulo, color] of [['hermes', 'Resumen de la semana', 'rgb(192, 152, 255)'], ['pi', 'Ordenar el catálogo', 'rgb(241, 190, 88)']]) {
    await pagina.locator('#core').hover()
    await pagina.locator('#app-' + id).click()
    await ve('.tab.on', titulo)
    assert.equal(await pagina.locator('.tab.on').evaluate(e => getComputedStyle(e).color), color)
    assert.equal(await pagina.locator('#input').isDisabled(), true)
    assert.equal(await pagina.locator('#input').getAttribute('placeholder'), 'Aquí solo se puede mirar')
  }
  const abiertas = [...hud.sesiones.values()].map(s => [s.app, s.status]).sort()
  assert.deepEqual(abiertas, [['hermes', 'busy'], ['pi', 'busy']])
})
