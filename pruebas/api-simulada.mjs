// API de Anthropic simulada: contesta con guiones fijos para probar Claude Code real
// sin gastar tokens ni usar credenciales. Solo escucha en 127.0.0.1.
//
// Cada petición busca el último "[[guion:nombre]]" que aparezca en los mensajes del
// usuario y responde con el paso que toque, contando las respuestas ya dadas desde ahí.
import http from 'node:http'

const espera = ms => new Promise(r => setTimeout(r, ms))

export function crearApiSimulada({ guiones, ritmo = 5, alPedir = () => {} }) {
  let n = 0
  const servidor = http.createServer(async (req, res) => {
    const trozos = []
    for await (const t of req) trozos.push(t)
    const ruta = req.url.split('?')[0]
    let cuerpo = {}
    try { cuerpo = JSON.parse(Buffer.concat(trozos).toString() || '{}') } catch {}
    if (req.method !== 'POST' || ruta !== '/v1/messages') {
      alPedir({ ruta, metodo: req.method })
      if (ruta === '/v1/messages/count_tokens') return json(res, 200, { input_tokens: 1000 })
      return json(res, 404, { type: 'error', error: { type: 'not_found_error', message: 'simulado' } })
    }
    const { nombre, paso, sistema } = situar(cuerpo)
    const guion = guiones[nombre]
    let bloques = guion ? guion[paso] : [{ texto: 'ok' }]
    if (typeof bloques === 'function') bloques = bloques(cuerpo)
    bloques ??= [{ texto: 'Fin del guion.' }]
    alPedir({ ruta, metodo: req.method, guion: nombre, paso, modelo: cuerpo.model, stream: !!cuerpo.stream, herramientas: (cuerpo.tools ?? []).map(t => t.name), mensajes: cuerpo.messages, sistema })
    await responder(res, cuerpo, bloques, ++n, ritmo)
  })
  return {
    escuchar: (puerto = 0) => new Promise(r => servidor.listen(puerto, '127.0.0.1', () => r(servidor.address().port))),
    cerrar: () => { servidor.closeAllConnections?.(); servidor.close() },
  }
}

function textoDe(contenido) {
  if (typeof contenido === 'string') return contenido
  return (contenido ?? []).filter(b => b.type === 'text').map(b => b.text).join('\n')
}

function situar(cuerpo) {
  const ms = cuerpo.messages ?? []
  let desde = -1, nombre = null
  for (let i = ms.length - 1; i >= 0 && nombre === null; i--) {
    if (ms[i].role !== 'user') continue
    const marcas = [...textoDe(ms[i].content).matchAll(/\[\[guion:([\w-]+)\]\]/g)]
    if (marcas.length) { nombre = marcas.at(-1)[1]; desde = i }
  }
  const paso = nombre === null ? 0 : ms.slice(desde + 1).filter(m => m.role === 'assistant').length
  return { nombre, paso }
}

function json(res, estado, dato) {
  res.writeHead(estado, { 'content-type': 'application/json' })
  res.end(JSON.stringify(dato))
}

/* Además de texto y herramientas, un paso puede llevar `latencia` (lo que tarda en empezar a
   contestar), `espera` (una pausa a mitad), `pensar` (razonamiento a la vista), `ensilencio`
   (razona ese tiempo sin enseñar nada, como los modelos nuevos) y `tokens` (los que declara). */
async function responder(res, cuerpo, bloques, n, ritmo) {
  const id = 'msg_sim_' + n
  const usage = { input_tokens: 1200, output_tokens: 1, cache_creation_input_tokens: 0, cache_read_input_tokens: 0 }
  const dato = clave => bloques.find(b => clave in b)?.[clave]
  const tokens = dato('tokens') ?? 40
  await espera(dato('latencia') ?? 0)
  bloques = bloques.filter(b => !('latencia' in b) && !('tokens' in b))
  const contenido = bloques.filter(b => !b.espera).map((b, i) =>
    b.herramienta ? { type: 'tool_use', id: `toolu_sim_${n}_${i}`, name: b.herramienta, input: b.entrada ?? {} }
      : b.pensar || b.ensilencio ? { type: 'thinking', thinking: b.pensar ?? '', signature: 'c2ltdWxhZG8=' }
        : { type: 'text', text: b.texto })
  const parada = contenido.some(b => b.type === 'tool_use') ? 'tool_use' : 'end_turn'
  const cabeceras = {
    'request-id': 'req_sim_' + n,
    'anthropic-ratelimit-unified-status': 'allowed',
    'anthropic-ratelimit-unified-5h-utilization': '0.64',
    'anthropic-ratelimit-unified-5h-status': 'allowed',
    'anthropic-ratelimit-unified-5h-reset': String(Math.floor(Date.now() / 1000) + 7200),
    'anthropic-ratelimit-unified-7d-utilization': '0.31',
    'anthropic-ratelimit-unified-7d-status': 'allowed',
    'anthropic-ratelimit-unified-7d-reset': String(Math.floor(Date.now() / 1000) + 400000),
    'anthropic-ratelimit-unified-representative-claim': 'five_hour',
  }
  if (!cuerpo.stream) {
    res.writeHead(200, { 'content-type': 'application/json', ...cabeceras })
    return res.end(JSON.stringify({ id, type: 'message', role: 'assistant', model: cuerpo.model, content: contenido, stop_reason: parada, stop_sequence: null, usage: { ...usage, output_tokens: tokens } }))
  }
  res.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-cache', ...cabeceras })
  const ev = d => res.write(`event: ${d.type}\ndata: ${JSON.stringify(d)}\n\n`)
  ev({ type: 'message_start', message: { id, type: 'message', role: 'assistant', model: cuerpo.model, content: [], stop_reason: null, stop_sequence: null, usage } })
  let i = 0
  for (const b of bloques) {
    if (b.espera) { await espera(b.espera); continue }
    const c = contenido[i]
    if (c.type === 'tool_use') {
      ev({ type: 'content_block_start', index: i, content_block: { ...c, input: {} } })
      for (const t of partir(JSON.stringify(c.input), ritmo ? 24 : 20000)) { ev({ type: 'content_block_delta', index: i, delta: { type: 'input_json_delta', partial_json: t } }); await espera(ritmo) }
    } else if (c.type === 'thinking') {
      ev({ type: 'content_block_start', index: i, content_block: { type: 'thinking', thinking: '', signature: '' } })
      if (b.ensilencio) await espera(b.ensilencio)
      else for (const t of partir(c.thinking, 12)) { ev({ type: 'content_block_delta', index: i, delta: { type: 'thinking_delta', thinking: t } }); await espera(ritmo) }
      ev({ type: 'content_block_delta', index: i, delta: { type: 'signature_delta', signature: c.signature } })
    } else {
      ev({ type: 'content_block_start', index: i, content_block: { type: 'text', text: '' } })
      for (const t of partir(c.text, 6)) { ev({ type: 'content_block_delta', index: i, delta: { type: 'text_delta', text: t } }); await espera(ritmo) }
    }
    ev({ type: 'content_block_stop', index: i })
    i++
  }
  ev({ type: 'message_delta', delta: { stop_reason: parada, stop_sequence: null }, usage: { output_tokens: tokens } })
  ev({ type: 'message_stop' })
  res.end()
}

const partir = (s, k) => s.match(new RegExp(`[\\s\\S]{1,${k}}`, 'g')) ?? ['']
