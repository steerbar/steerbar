// Imita a la app de escritorio: aloja Claude Code real con el SDK oficial, igual que
// hace la pestaña Code (entrada continua, permisos gestionados por el anfitrión).
import { createRequire } from 'node:module'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const SDK = process.env.STEERBAR_SDK ?? fileURLToPath(new URL('node_modules/@anthropic-ai/claude-agent-sdk/sdk.mjs', import.meta.url))
const { query, tool, createSdkMcpServer } = await import(pathToFileURL(path.resolve(SDK)).href)
const { z } = createRequire(pathToFileURL(path.resolve(SDK)))('zod')

export function abrirSesion({ env, cwd, claude = process.env.STEERBAR_CLAUDE, alPedirPermiso, alMensaje = () => {}, opciones = {}, plugins }) {
  const cola = []
  let despertar = null, cerrada = false
  async function* entrada() {
    while (true) {
      while (cola.length) yield cola.shift()
      if (cerrada) return
      await new Promise(r => { despertar = r })
    }
  }
  const mensajes = []
  const permisos = []
  const errores = []
  const corte = new AbortController()
  const q = query({
    prompt: entrada(),
    options: {
      abortController: corte,
      cwd,
      env,
      pathToClaudeCodeExecutable: claude,
      includePartialMessages: true,
      settingSources: ['user', 'project', 'local'],
      systemPrompt: { type: 'preset', preset: 'claude_code' },
      stderr: t => errores.push(t),
      ...(plugins ? { plugins } : {}),
      canUseTool: (herramienta, datos, ctx) => {
        const p = { herramienta, datos, id: ctx.toolUseID, sugerencias: ctx.suggestions, agente: ctx.agentID, cancelado: false, t: Date.now() }
        permisos.push(p)
        return new Promise(resolver => {
          p.responder = r => { p.respondido = r; resolver(r) }
          ctx.signal.addEventListener('abort', () => { p.cancelado = Date.now(); resolver({ behavior: 'deny', message: 'cancelado' }) })
          alPedirPermiso?.(p)
        })
      },
      ...opciones,
    },
  })
  const fin = (async () => {
    try { for await (const m of q) { mensajes.push(m); alMensaje(m) } } catch (e) { errores.push(String(e?.stack ?? e)) }
  })()
  const sesion = {
    q, mensajes, permisos, errores, fin,
    enviar(texto) { cola.push({ type: 'user', message: { role: 'user', content: texto }, parent_tool_use_id: null, session_id: '' }); despertar?.() },
    cerrar() { cerrada = true; despertar?.() },
    abortar: () => corte.abort(),
    id: () => mensajes.find(m => m.session_id)?.session_id,
    resultados: () => mensajes.filter(m => m.type === 'result'),
    async hasta(cond, ms = 30000, que = 'condición') {
      const t = Date.now()
      while (Date.now() - t < ms) { const v = cond(sesion); if (v) return v; await new Promise(r => setTimeout(r, 25)) }
      throw new Error(`No se cumplió en ${ms} ms: ${que}\n${errores.join('').slice(-1500)}`)
    },
  }
  return sesion
}

// Las herramientas que la app de escritorio le da a Claude y que Steerbar entiende. `alUsar`
// recibe cada llamada; si lanza un error, la herramienta falla.
export function herramientasDeLaApp(alUsar = async () => {}) {
  const forma = Object.fromEntries(['scope', 'items', 'advance', 'done', 'start', 'coordinate', 'apps', 'reason'].map(k => [k, z.any().optional()]))
  const servidor = (name, nombres) => createSdkMcpServer({ name, tools: nombres.map(n => tool(n, n, forma, async datos => {
    await alUsar(n, datos)
    return { content: [{ type: 'text', text: 'ok' }] }
  })) })
  return { ccd_turn: servidor('ccd_turn', ['update_plan', 'wrap_up']), 'computer-use': servidor('computer-use', ['screenshot', 'left_click', 'request_access']) }
}

// Lo que cualquier programa necesita del sistema para arrancar. Las de Windows, si faltan, lo dejan sin red.
export const sistema = Object.fromEntries(['PATH', 'PATHEXT', 'SystemRoot', 'ComSpec', 'TEMP', 'TMP'].filter(k => process.env[k]).map(k => [k, process.env[k]]))

// Entorno limpio: nada de la sesión que lanza las pruebas llega a las sesiones de prueba.
export function entornoLimpio({ puertoApi, casa, extra = {} }) {
  return {
    ...sistema, HOME: casa, USERPROFILE: casa, TERM: 'xterm', LANG: 'C.UTF-8',
    CLAUDE_CONFIG_DIR: path.join(casa, '.claude'),
    ANTHROPIC_BASE_URL: `http://127.0.0.1:${puertoApi}`,
    ANTHROPIC_API_KEY: 'clave-de-prueba',
    DISABLE_AUTOUPDATER: '1', CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: '1',
    ...extra,
  }
}
