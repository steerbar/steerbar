// ChatGPT de mentira para las pruebas: hace de aplicación, con el Codex de verdad que lleva dentro,
// y de modelo. No gasta tokens ni usa ninguna cuenta.
import { spawn, spawnSync } from 'node:child_process'
import fs from 'node:fs'
import http from 'node:http'
import path from 'node:path'
import { createInterface } from 'node:readline'
import { fileURLToPath } from 'node:url'
import { sistema } from './anfitrion.mjs'

const CODEX = process.env.STEERBAR_CODEX ?? path.join(path.dirname(fileURLToPath(import.meta.url)), 'node_modules/@openai/codex/bin/codex.js')
export const hayCodex = spawnSync(process.execPath, [CODEX, '--version']).status === 0

const pausa = ms => new Promise(r => setTimeout(r, ms))
const ids = new Intl.NumberFormat('es', { minimumIntegerDigits: 4, useGrouping: false })

/* El modelo. `guiones` dice qué hace con cada mensaje: una lista de pasos { di, programa, llama }.
   Cuando se acaban, se despide y termina el turno. */
function crearModelo(guiones) {
  let n = 0
  const servidor = http.createServer(async (peticion, respuesta) => {
    let cuerpo = ''
    for await (const trozo of peticion) cuerpo += trozo
    if (!peticion.url.includes('/responses')) return respuesta.end('{"object":"list","data":[],"models":[]}')
    const id = ids.format(++n), entrada = JSON.parse(cuerpo).input, dicho = i => JSON.stringify(i.content ?? '')
    const suyo = i => i.type === 'agent_message' || (i.type === 'message' && i.role === 'user' && Object.keys(guiones).some(g => dicho(i).includes(g)))
    const ultimo = entrada.findLastIndex(suyo)
    const pasos = guiones[Object.keys(guiones).find(g => ultimo >= 0 && dicho(entrada[ultimo]).includes(g))] ?? []
    const paso = pasos[entrada.slice(ultimo + 1).filter(i => i.type.endsWith('_output')).length]
    const luego = segundos => String(Math.floor(Date.now() / 1000) + segundos)
    respuesta.writeHead(200, {
      'content-type': 'text/event-stream', 'x-codex-active-limit': 'codex', 'x-codex-plan-type': 'plus',
      'x-codex-primary-used-percent': '20', 'x-codex-primary-window-minutes': '300', 'x-codex-primary-reset-at': luego(7200),
      'x-codex-secondary-used-percent': '41', 'x-codex-secondary-window-minutes': '10080', 'x-codex-secondary-reset-at': luego(300000),
    })
    const enviar = (type, datos) => respuesta.write(`event: ${type}\ndata: ${JSON.stringify({ type, ...datos })}\n\n`)
    const hecho = item => enviar('response.output_item.done', { output_index: 0, item })
    enviar('response.created', { response: { id } })
    await pausa(200)
    const di = paso ? paso.di : 'Hecho: **todo listo**.'
    if (di) hecho({ type: 'message', role: 'assistant', id: 'msg_' + id, phase: paso ? 'commentary' : 'final_answer', content: [{ type: 'output_text', text: di }] })
    if (paso?.programa) hecho({ type: 'custom_tool_call', id: 'ctc_' + id, call_id: 'call_' + id, name: 'exec', namespace: 'functions', input: paso.programa })
    if (paso?.llama) hecho({ type: 'function_call', id: 'fc_' + id, call_id: 'call_' + id, namespace: paso.llama[0], name: paso.llama[1], arguments: JSON.stringify(paso.llama[2] ?? {}) })
    enviar('response.completed', { response: { id, usage: { input_tokens: 9000, input_tokens_details: { cached_tokens: 0 }, output_tokens: 60, output_tokens_details: { reasoning_tokens: 20 }, total_tokens: 9060 } } })
    respuesta.end()
  })
  return servidor
}

/* La aplicación: abre Codex igual que ella, con una conversación en `cwd`. `alPedir` contesta los
   permisos y las preguntas que le llegan. */
export async function abrirChatGPT({ casa, cwd, guiones, conPlan = true, alPedir = () => ({ decision: 'accept' }) }) {
  const modelo = crearModelo(guiones)
  await new Promise(r => modelo.listen(0, '127.0.0.1', r))
  fs.mkdirSync(path.join(casa, 'sessions'), { recursive: true })
  fs.writeFileSync(path.join(casa, 'config.toml'), `model = "gpt-6.2-sol"
model_provider = "simulado"
[model_providers.simulado]
name = "Simulado"
base_url = "http://127.0.0.1:${modelo.address().port}/v1"
wire_api = "responses"
[analytics]
enabled = false
[features]
daemon_auto_start = false
daemon_updates = false
${conPlan ? '[tools.update_plan]\nenabled = true\n' : ''}[sandbox_workspace_write]
exclude_slash_tmp = true
exclude_tmpdir_env_var = true
`)
  const hijo = spawn(process.execPath, [CODEX, 'app-server'], { env: { ...sistema, HOME: path.dirname(casa), USERPROFILE: path.dirname(casa), CODEX_HOME: casa, RUST_LOG: 'off' }, stdio: ['pipe', 'pipe', 'ignore'] })
  const pendientes = new Map(), avisos = [], pedidos = []
  let n = 0
  const escribir = m => hijo.stdin.write(JSON.stringify(m) + '\n')
  createInterface({ input: hijo.stdout }).on('line', linea => {
    const m = JSON.parse(linea)
    if (m.id == null) return avisos.push(m)
    if (m.method) { pedidos.push(m); return Promise.resolve(alPedir(m)).then(result => escribir({ id: m.id, result })) }
    const [si, no] = pendientes.get(m.id)
    m.error ? no(new Error(m.error.message)) : si(m.result)
  })
  const pedir = (method, params) => new Promise((si, no) => { pendientes.set(++n, [si, no]); escribir({ id: n, method, params }) })
  await pedir('initialize', { clientInfo: { name: 'Codex Desktop', title: 'ChatGPT', version: '1' }, capabilities: { experimentalApi: true } })
  escribir({ method: 'initialized' })
  const nueva = async () => (await pedir('thread/start', { cwd, approvalPolicy: 'on-request', sandbox: 'workspace-write' })).thread.id
  return {
    id: await nueva(), pedir, pedidos,
    async nueva() { this.id = await nueva() },
    async decir(texto, mas) { return (await pedir('turn/start', { threadId: this.id, input: [{ type: 'text', text: texto }], ...mas })).turn.id },
    parar(turno) { return pedir('turn/interrupt', { threadId: this.id, turnId: turno }) },
    leido: () => avisos.filter(a => a.method === 'item/started' && a.params.item.type === 'userMessage').map(a => a.params.item.content[0].text),
    /* Lo que haces tú en sus ajustes al aprobar un aviso */
    async aprobarAvisos() {
      const { data } = await pedir('hooks/list', { cwds: [cwd] })
      const edits = data[0].hooks.map(h => ({ keyPath: `hooks.state.${JSON.stringify(h.key)}.trusted_hash`, value: h.currentHash, mergeStrategy: 'replace' }))
      await pedir('config/batchWrite', { edits, reloadUserConfig: true })
    },
    cerrar: () => new Promise(r => { hijo.on('exit', r); hijo.kill(); modelo.close(); modelo.closeAllConnections() }),
  }
}
