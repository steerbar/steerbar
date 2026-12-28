// Banco de pruebas: el núcleo de Steerbar y Claude Code de verdad, con el plugin instalado
// como lo estaría en un PC y una API simulada. No gasta tokens ni usa ninguna cuenta.
import { spawn } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { crearApiSimulada } from './api-simulada.mjs'
import { abrirSesion, entornoLimpio, sistema } from './anfitrion.mjs'

const RAIZ = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..')
const NUCLEO = process.env.STEERBAR_NUCLEO ?? path.join(RAIZ, 'app/target/debug/steerbar-nucleo')
const pausa = ms => new Promise(r => setTimeout(r, ms))

// Ningún núcleo sobrevive a las pruebas, aunque se corten a mitad
const nucleos = new Set()
process.on('exit', () => { for (const hijo of nucleos) hijo.kill('SIGKILL') })
for (const senal of ['SIGINT', 'SIGTERM']) process.on(senal, () => process.exit(1))

export const T = texto => ({ texto })
export const H = (herramienta, entrada = {}) => ({ herramienta, entrada })
export const espera = ms => ({ espera: ms })

export async function montar({ guiones, ritmo, plugin = true }) {
  const base = fs.mkdtempSync(path.join(os.tmpdir(), 'steerbar-'))
  const casa = path.join(base, 'casa'), datos = path.join(casa, '.steerbar')
  fs.mkdirSync(path.join(casa, '.claude/skills'), { recursive: true })
  if (plugin) fs.cpSync(path.join(RAIZ, 'plugin'), path.join(casa, '.claude/skills/steerbar'), { recursive: true })
  const peticiones = []
  const api = crearApiSimulada({ guiones, ritmo, alPedir: p => peticiones.push(p) })
  const puertoApi = await api.escuchar()
  const abiertas = []
  const banco = {
    base, casa, datos, peticiones, hud: null,

    /* Deja encendido un plugin, como si la persona ya lo hubiera dado por bueno */
    encender(id) {
      const archivo = path.join(datos, 'plugins.json'), guardado = fs.existsSync(archivo) ? JSON.parse(fs.readFileSync(archivo, 'utf8')) : { on: {} }
      guardado.on[id] = ''
      fs.writeFileSync(archivo, JSON.stringify(guardado))
    },

    /* Un plugin con un agente que no cuenta nada: sus conversaciones se las inventa cada prueba */
    ponerAgente(id, name, color) {
      const carpeta = path.join(datos, 'plugins', id)
      fs.mkdirSync(carpeta, { recursive: true })
      fs.writeFileSync(path.join(carpeta, 'steerbar.json'), JSON.stringify({ api: 1, id, name, run: [process.execPath, '-e', 'process.stdin.resume()'], agent: { color } }))
      banco.encender(id)
    },

    async abrirHud(extra = {}) {
      const hijo = spawn(NUCLEO, [], { env: {
        ...sistema, HOME: casa, USERPROFILE: casa, APPDATA: path.join(casa, '.config'), LOCALAPPDATA: casa,
        CODEX_HOME: path.join(casa, '.codex'), HERMES_HOME: path.join(casa, '.hermes'),
        PI_CODING_AGENT_SESSION_DIR: path.join(casa, '.pi/agent/sessions'), ...extra,
      }, stdio: ['ignore', 'pipe', 'ignore'] })
      nucleos.add(hijo)
      hijo.on('exit', () => nucleos.delete(hijo))
      const url = await new Promise((si, no) => {
        let salida = ''
        hijo.stdout.on('data', d => { salida += d; const m = /(http:\/\/\S+)/.exec(salida); if (m) si(m[1]) })
        hijo.on('exit', codigo => no(new Error('El núcleo se ha cerrado: ' + codigo)))
      })
      banco.hud = await conectar(url)
      banco.hud.cerrar = (senal = 'SIGINT') => new Promise(r => {
        if (hijo.exitCode !== null || hijo.signalCode) return r()
        hijo.on('exit', r)
        hijo.kill(senal)
      })
      return banco.hud
    },

    abrirSesion({ proyecto = 'proyecto', extra = {}, ...resto } = {}) {
      const cwd = path.join(base, proyecto)
      fs.mkdirSync(cwd, { recursive: true })
      const env = entornoLimpio({ puertoApi, casa, extra })
      for (const k in env) if (env[k] === null) delete env[k]
      const s = abrirSesion({ env, cwd, ...resto })
      s.cwd = cwd
      abiertas.push(s)
      return s
    },

    async desmontar() {
      for (const s of abiertas) s.cerrar()
      await Promise.race([Promise.all(abiertas.map(s => s.fin)), pausa(1000)])
      for (const s of abiertas) s.abortar()
      await banco.hud?.cerrar()
      api.cerrar()
      // Windows tarda en soltar los archivos de un programa que se acaba de cerrar
      await fs.promises.rm(base, { recursive: true, force: true, maxRetries: 12, retryDelay: 100 })
    },
  }
  return banco
}

// Se conecta como la interfaz: recibe la foto inicial y después cada novedad
async function conectar(url) {
  const { origin, hash } = new URL(url), clave = hash.slice(1)
  const cabeceras = { authorization: 'Bearer ' + clave }
  const hud = {
    origin, clave, sesiones: new Map(), permisos: new Map(), historia: [], textos: new Map(),
    async pedir(ruta, cuerpo) {
      const r = await fetch(origin + ruta, { method: 'POST', headers: { ...cabeceras, 'content-type': 'application/json' }, body: JSON.stringify(cuerpo) })
      return { estado: r.status, ...(await r.json().catch(() => ({}))) }
    },
    responder: (id, respuesta) => hud.pedir('/ui/answer', { request: id, answer: respuesta }),
    async enviar(sesion, texto) { const id = crypto.randomUUID(); return { ...(await hud.pedir('/ui/send', { session: sesion, id, text: texto })), id } },
    imagen: id => fetch(`${origin}/ui/image/${id}`, { headers: cabeceras }),
    sesion: proyecto => [...hud.sesiones.values()].find(s => s.project === proyecto),
    texto: id => hud.textos.get(id)?.valor ?? '',
    async hasta(condicion, que, ms = 15000) {
      const t = Date.now()
      while (Date.now() - t < ms) { const v = condicion(hud); if (v) return v; await pausa(15) }
      throw new Error(`No ha llegado en ${ms} ms: ${que}\n${JSON.stringify(hud.historia.slice(-6)).slice(0, 1800)}`)
    },
  }
  const aplicar = m => {
    hud.historia.push({ t: Date.now(), ...m })
    if (m.type === 'hello') {
      for (const s of m.sessions) { hud.sesiones.set(s.id, { id: s.id, online: s.online, ...s.set }); hud.textos.set(s.id, { turno: s.text.turn, valor: s.text.add }) }
      for (const r of m.requests) hud.permisos.set(r.id, r)
    } else if (m.type === 'session') hud.sesiones.set(m.session, { ...hud.sesiones.get(m.session), id: m.session, online: m.online, ...m.set })
    else if (m.type === 'text') hud.textos.set(m.session, { turno: m.turn, valor: (hud.textos.get(m.session)?.valor ?? '').slice(0, m.at) + m.add })
    else if (m.type === 'request') hud.permisos.set(m.request.id, m.request)
    else if (m.type === 'closed') hud.permisos.delete(m.request)
  }
  const r = await fetch(origin + '/ui/events', { headers: cabeceras })
  if (!r.ok) throw new Error('La interfaz no puede entrar: ' + r.status)
  ;(async () => {
    let resto = ''
    for await (const trozo of r.body.pipeThrough(new TextDecoderStream())) {
      const lineas = (resto + trozo).split('\n')
      resto = lineas.pop()
      for (const l of lineas) aplicar(JSON.parse(l))
    }
  })().catch(() => {})
  await hud.hasta(h => h.historia.length, 'la foto inicial')
  return hud
}
