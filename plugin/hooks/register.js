// Steerbar · plugin para Claude Code
//
// Publica lo que pasa en esta sesión (texto en vivo, herramientas, subagentes, tareas,
// capturas, límites) en la app Steerbar, que escucha en 127.0.0.1. En sentido contrario
// trae los mensajes que escribes en Steerbar y tus respuestas a permisos y preguntas.
//
// - No llama a ningún modelo ni añade nada a la conversación: no gasta tokens.
// - Si Steerbar no está abierto no hace nada; mira cada dos segundos si ha llegado.
// - Las ventanas de permiso de Claude salen como siempre: gana quien conteste antes.
import { basename, configDir, shortInput, clip, sameInput, PLAN, planAfter } from './util.js'
import { newNonce, proof } from './prueba.js'
import { newPace, enter, newPen, doing, turnPen, stepDone } from './pace.js'

const FLUSH_MS = 60          // junta los cambios antes de enviarlos
const TICK_MS = 2000
const MAX_TOOLS = 40
const MAX_TEXT = 200000
const MAX_ASK = 400000       // lo más largo que se enseña en un permiso; uno mayor se contesta en Claude
// Las herramientas que trabajan en la pantalla entera; las `app_…` van directas a su ventana
const SCREEN = /^mcp__computer-use__(screenshot|zoom|scroll|mouse_move|(computer_)?batch|left_mouse_(down|up)|(left|right|middle|double|triple)_click(_drag)?|key|hold_key|type)$/

/* ---------- Estado de esta sesión ---------- */

const fresh = () => ({
  app: 'claude', project: '', cwd: '', title: '', model: '', transcript: '',
  status: 'idle', waitingFor: '', turn: null, pace: newPace(), pens: [],
  tools: [], agents: [], tasks: [], images: [], folding: false,
  context: null, limits: [], limitsAt: 0, cost: null, final: null,
})

let link = null              // { base, token } mientras Steerbar responde
let connecting = false
let sid = ''                 // empty between one conversation and the next: nothing is reported then
let ended = ''               // the one that has just closed, which may still be listed as the current one
let named = {}               // a conversation's title arrives before the conversation does
let following = null
let tasksDir = ''
let visible = false          // en la app, una sesión sin ningún turno no se enseña
let state = fresh()
let dirty = new Set()        // campos de `state` que Steerbar aún no tiene
let live = { turn: '', text: '', from: 0, sent: 0 }   // from: dónde empieza lo último que escribe
let answer = ''              // texto del último paso: la respuesta final si no hay más
let ledger = {}              // since: from when Claude Code counts what was spent. read: when it picked up that figure
let flushing = null          // el envío en marcha
let scheduled = false
let listening = ''           // the conversation whose messages are awaited
const requests = new Map()   // permisos y preguntas a la espera de respuesta
const asks = new Map()       // llamadas que necesitan permiso: id → { tool, input, agentId }
const agents = new Map()
const flows = new Map()      // what each workflow is called: its run → name
const pens = new Map()       // pasos que se están escribiendo ahora, también los de subagentes
const planning = new Map()   // cambios del plan pedidos y aún sin confirmar: id → { tool, input }
let plan = []

/* ---------- Conexión con Steerbar ---------- */

async function connect($) {
  if (link || connecting || !visible) return
  connecting = true
  try {
    const dir = (await $.env.get('STEERBAR_DIR')) ??
      `${(await $.env.get('USERPROFILE')) ?? (await $.env.get('HOME'))}/.steerbar`
    const { port, token } = JSON.parse(await $.fs.read(`${dir}/conexion.json`))
    const base = `http://127.0.0.1:${Number(port)}`
    if (!(await isSteerbar($, base, Number(port), String(token)))) return
    link = { base, token: String(token) }
    if (!state.turn) await resume($)
    retell()
    await present($)
  } catch {
    link = null              // Steerbar no está abierto
  } finally {
    connecting = false
  }
}

// Si Steerbar se ha cerrado de golpe, su puerto lo puede tener ahora otro programa. Antes de darle la clave y
// lo que pasa aquí, tiene que demostrar que ya la sabe.
async function isSteerbar($, base, port, token) {
  const nonce = newNonce()
  const r = await $.http.fetch(`${base}/hola`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ nonce }) })
  return r.ok && JSON.parse(r.text).proof === proof(token, port, nonce)
}

// Reports what Steerbar doesn't have and, once it knows the session, waits for what you write to it
async function present($) {
  if (!link) return connect($)
  await flush($)
  void listen($)
}

// When Steerbar's version changes so does this plugin, and Claude Code reloads it once the session is idle.
// Steerbar remembers what the previous one reported, so the last turn isn't lost. The same goes for returning
// to a conversation with /resume.
async function resume($) {
  const session = sid, known = await post($, '/plugin/known', { session })
  if (!known?.set?.turn || state.turn || session !== sid) return
  for (const key of ['turn', 'tools', 'images', 'pace', 'final']) state[key] = known.set[key]
  for (const a of known.set.agents) agents.set(a.id, a)
  live = { turn: known.text.turn, text: known.text.add, from: known.text.from, sent: 0 }
  showAgents($)
  // If it has less than before it isn't the same count: the previous process closed without writing it down
  const { cost } = known.set
  if (cost && state.cost?.usd >= cost.usd) state.cost.read = ledger.read = cost.read
  await syncAgents($)
}

async function post($, path, body, headers) {
  const via = link
  if (!via) return null
  try {
    const r = await $.http.fetch(via.base + path, {
      method: 'POST',
      headers: { authorization: `Bearer ${via.token}`, 'content-type': 'application/json', ...headers },
      body: headers ? body : JSON.stringify(body),
    })
    if (!r.ok) throw new Error(`Steerbar respondió ${r.status}`)
    return r.text ? JSON.parse(r.text) : {}
  } catch {
    if (link === via) link = null
    return null
  }
}

// The next thing sent carries the whole conversation
function retell() {
  dirty = new Set(Object.keys(state))
  live.sent = 0
}

function change($, patch) {
  Object.assign(state, patch)
  for (const key in patch) dirty.add(key)
  soon($)
}

function soon($) {
  if (scheduled || !link) return
  scheduled = true
  $.clock.after(FLUSH_MS, () => { scheduled = false; return flush($) })
}

async function flush($) {
  if (flushing || !link || !visible) return flushing
  flushing = send($)
  try { await flushing } finally { flushing = null }
  if (dirty.size || live.sent < live.text.length) soon($)
}

async function send($) {
  const session = sid, set = {}
  for (const key of dirty) set[key] = state[key]
  dirty = new Set()
  const body = { session, set }
  if (live.sent < live.text.length || live.sent === 0) {
    body.text = { turn: live.turn, from: live.from, at: live.sent, add: live.text.slice(live.sent) }
    live.sent = live.text.length
  }
  const r = await post($, '/plugin/state', body)
  if (r?.full && session === sid) retell()   // Steerbar didn't know the session
}

/* ---------- Mensajes que llegan de Steerbar ---------- */

// Con $.http.fetch, Claude Code daría la sesión por ocupada mientras la consulta esté
// abierta y no diría nunca que ha terminado. Con $.http.stream no pasa.
async function listen($) {
  if (!link || !visible || listening === sid) return
  const session = listening = sid
  while (link && listening === session) {
    const via = link
    let body = ''
    try {
      const feed = $.http.stream(`${via.base}/plugin/inbox`, {
        method: 'POST',
        headers: { authorization: `Bearer ${via.token}`, 'content-type': 'application/json' },
        body: JSON.stringify({ session }),
      })
      for await (const part of feed) body += part.text
      if (!(await feed.result).ok) throw new Error('Steerbar no acepta la consulta')
      for (const c of JSON.parse(body).commands) void run($, session, c)
    } catch {
      if (link === via) link = null
    }
  }
  if (listening === session) listening = ''
}

async function run($, session, c) {
  if (c.kind !== 'send') return
  try {
    // If it has changed in the meantime, what was meant for one isn't written to the other
    if ((await $.session.id()) !== session) throw new Error('Esa conversación está cerrada')
    // Con wait:false entra en el siguiente paso del turno en marcha, sin esperar a que acabe
    const sent = $.prompt.submit({ text: c.text, asUser: true, wait: false })
    void post($, '/plugin/result', { session, command: c.id, status: 'queued' })
    const r = await sent
    await post($, '/plugin/result', { session, command: c.id, ...(r?.drop ? { status: 'refused', reason: r.drop } : { status: 'delivered' }) })
  } catch (error) {
    await post($, '/plugin/result', { session, command: c.id, status: 'refused', reason: String(error?.message ?? error) })
  }
}

/* ---------- Sesión ---------- */

async function begin($) {
  visible = false            // until everything about it is known
  listening = ended = ''
  sid = await $.session.id()
  state = fresh()
  live = { turn: '', text: '', from: 0, sent: 0 }
  answer = ''
  plan = []
  for (const waiting of [requests, asks, agents, pens, planning]) waiting.clear()
  const [cwd, root, model, info, turns] = [await $.session.cwd(), await $.session.root(), await $.session.model(), await $.session.info(), await $.session.turns()]
  const config = configDir(info.transcriptPath)
  tasksDir = config && `${config}/tasks/${sid}`
  Object.assign(state, { cwd, project: basename(root || cwd), model, transcript: info.transcriptPath ?? '' })
  if (info.state) Object.assign(state, { status: info.state.status, waitingFor: info.state.waitingFor ?? '' })
  await readTasks($)
  const spoken = turns > 0 && await recall($)
  if (named.id === sid && named.title) state.title = named.title
  const usage = await $.session.usage()
  ledger = { since: usage.startedAt, read: await $.clock.now() }
  await measure($, usage)
  await resume($)
  // In a terminal, a session that has just opened is already in view, and can be written to from here
  visible = spoken || (await $.env.get('CLAUDE_CODE_ENTRYPOINT')) === 'cli'
  retell()
}

/* With /clear, /resume or /branch the process carries on with another conversation, and nobody says it is
   already in place: it is checked on every state change and, just in case, every so often. */
const follow = $ => (following ??= catchUp($).catch(() => {}).finally(() => { following = null }))

async function catchUp($) {
  const id = await $.session.id()
  if (id === sid || id === ended) return
  if (sid) void post($, '/plugin/bye', { session: sid })
  await begin($)
  void present($)
}

// When a conversation is resumed (or Steerbar is installed halfway through) it recovers the title, the plan and
// the last reply. Says whether anything has been said: after a /clear there is only the command itself.
async function recall($) {
  const rows = await $.session.messages()
  if ('deny' in rows) return true
  // Anything starting with a tag was put there by Claude Code: a `/…` command or a notice
  const first = rows.find(m => m.role === 'user' && m.text.trim() && !m.text.trim().startsWith('<'))
  const last = rows.findLast(m => m.role === 'assistant' && m.text.trim())
  if (first) state.title = clip(first.text, 90)
  if (last) state.final = { text: last.text, at: 0 }
  for (const use of rows.flatMap(m => m.toolUses)) if (PLAN.test(use.tool) && use.text !== undefined && !use.isError) plan = planAfter(plan, use)
  if (unfinished(plan)) state.tasks = plan
  return Boolean(first || last)
}

/* Claude dice los límites en cada respuesta del modelo. Sin un turno en marcha repite los de la
   última, que pueden ser de hace horas: solo se apunta la hora de los que son de ahora. */
async function measure($, u) {
  const context = u.context ? { percent: u.context.percent ?? null, tokens: u.context.tokens ?? null, window: u.context.window ?? null } : null
  const limits = u.rateLimits ?? []
  change($, { context, limits })
  spend($, u.cost)
  if (limits.length && state.turn && !state.turn.end) change($, { limitsAt: await $.clock.now() })
}

// It is an estimate by Claude Code, the same one /cost gives
function spend($, cost) {
  if (cost && cost.usd !== state.cost?.usd) change($, { cost: { usd: cost.usd, unknown: Boolean(cost.hasUnknownPrice), ...ledger } })
}

/* ---------- Plan y tareas ---------- */

const unfinished = tasks => tasks.some(t => t.status !== 'completed')


// Claude Code guarda cada tarea en su propio archivo; leerlos da la lista exacta,
// también al reanudar una conversación.
async function readTasks($) {
  if (!tasksDir) return
  try {
    const names = (await $.fs.list(tasksDir)).map(f => f.name).filter(n => /^\d+\.json$/.test(n))
    names.sort((a, b) => parseInt(a) - parseInt(b))
    const tasks = []
    for (const name of names.slice(-60)) {
      const t = JSON.parse(await $.fs.read(`${tasksDir}/${name}`))
      if (t.status !== 'deleted') tasks.push({ id: t.id, subject: t.subject, active: t.activeForm ?? '', status: t.status })
    }
    change($, { tasks })
  } catch { /* la sesión no usa lista de tareas */ }
}

/* ---------- Herramientas ---------- */

function toolAsked($, e, decision, at) {
  if (e.tool === 'TodoWrite' && !e.agentId && Array.isArray(e.input?.todos)) {
    change($, { tasks: e.input.todos.map((t, i) => ({ id: String(i + 1), subject: t.content, active: t.activeForm ?? '', status: t.status })) })
  }
  if (PLAN.test(e.tool) && !e.agentId) planning.set(e.tool_use_id, { tool: e.tool, input: e.input })
  if (decision === 'ask') asks.set(e.tool_use_id, { tool: e.tool, input: e.input, agentId: e.agentId })
  const tool = { id: e.tool_use_id, name: e.tool, input: shortInput(e.input), agent: e.agentId ?? '', turn: state.turn?.id ?? '', at, end: 0, status: decision === 'deny' ? 'denied' : 'running' }
  if (decision === 'deny') tool.end = at
  change($, { tools: [...state.tools.filter(t => t.id !== tool.id), tool].slice(-MAX_TOOLS) })
  if (e.agentId && agents.has(e.agentId)) { agents.get(e.agentId).tool = { name: e.tool, input: tool.input }; showAgents($) }
}

function toolEnded($, id, status, at) {
  asks.delete(id)
  closeRequest($, id, 'app')
  const i = state.tools.findIndex(t => t.id === id)
  if (i < 0 || state.tools[i].end) return
  const tools = state.tools.slice()
  tools[i] = { ...tools[i], status, end: at }
  change($, { tools })
}

async function toolResult($, e) {
  const at = await $.clock.now(), name = e.origin?.tool ?? ''
  for (const block of e.message.content) {
    if (block.type !== 'tool_result') continue
    toolEnded($, block.tool_use_id, block.is_error ? 'error' : 'ok', at)
    const step = planning.get(block.tool_use_id)
    planning.delete(block.tool_use_id)
    if (step && !block.is_error) { plan = planAfter(plan, step); change($, { tasks: plan }) }
    if (!Array.isArray(block.content)) continue
    let n = 0
    for (const part of block.content) {
      if (part.type === 'image' && part.source?.type === 'base64') await sendImage($, `${block.tool_use_id}-${n++}`, name, part.source, at)
    }
  }
  if (/^Task(Create|Update|Stop|List)$/.test(name) && !e.agentId) await readTasks($)
}

async function sendImage($, id, tool, source, at) {
  if (!link) return
  const query = `session=${encodeURIComponent(sid)}&id=${encodeURIComponent(id)}`
  const r = await post($, `/plugin/image?${query}`, { base64: source.data }, { 'content-type': source.media_type })
  if (r) change($, { images: [...state.images, { id, tool, at }].slice(-12) })
}

/* ---------- Ritmo ---------- */

// Mientras te espera a ti, lo demás no cuenta aunque el paso siga acabando de llegar
async function phase($, name) {
  enter(state.pace, name && state.status === 'waiting' ? 'you' : name, await $.clock.now())
  change($, { pace: state.pace })
}

function showPens($) {
  change($, { pens: [...pens.values()].map(({ id, chars, think, since }) => ({ id, chars, think, since })) })
}

/* ---------- Subagentes ---------- */

const RUNNING = new Set(['running', 'pending', 'waiting'])

function showAgents($) {
  change($, { agents: [...agents.values()] })
}

async function syncAgents($) {
  const now = await $.clock.now()
  const seen = new Set(), was = JSON.stringify([...agents.values()])
  for (const a of await $.agent.list()) {
    seen.add(a.id)
    const old = agents.get(a.id)
    const running = RUNNING.has(a.taskStatus) && !old?.end
    agents.set(a.id, {
      ...old, id: a.id, type: a.type, name: a.description || a.label || a.type, parent: a.parentId ?? '', at: a.startTime,
      status: running ? 'running' : old?.end ? old.status : a.taskStatus, end: running ? 0 : old?.end || now,
    })
  }
  // The ones from a workflow are never in that list: their absence doesn't mean they have finished
  for (const [id, a] of agents) if (!a.end && !a.run && !seen.has(id) && now - a.at > TICK_MS) agents.set(id, { ...a, status: 'completed', end: now })
  if (JSON.stringify([...agents.values()]) !== was) showAgents($)
}

function agentEnded($, id, status, at) {
  const a = agents.get(id)
  if (!a) return
  agents.set(id, { ...a, status, end: at, tool: null })
  showAgents($)
}

// One from a workflow may take more than one turn, and in between it looks finished
function agentBack($, id) {
  const a = agents.get(id)
  if (!a?.run || !a.end) return
  agents.set(id, { ...a, status: 'running', end: 0 })
  showAgents($)
}

function nameFlow($, id, name) {
  flows.set(id, name)
  for (const [key, a] of agents) if (a.run?.id === id) agents.set(key, { ...a, run: { id, name } })
  showAgents($)
}

/* ---------- Permisos y preguntas ---------- */

// Espera a que contestes en Steerbar. Devuelve null si contestas en Claude, si Steerbar se cierra o si
// no se puede enseñar entero: nadie debe aprobar algo sin verlo.
async function ask($, e) {
  if (!link || JSON.stringify(e.tool_input ?? {}).length > MAX_ASK) return null
  let id = ''
  for (const [key, a] of asks) if (a.tool === e.tool_name && !requests.has(key) && sameInput(a.input, e.tool_input)) id = key
  id ||= `permiso-${await $.clock.now()}-${requests.size}`
  const request = {
    id, tool: e.tool_name, input: e.tool_input, agent: e.agent_id ?? '',
    kind: e.tool_name === 'AskUserQuestion' ? 'question' : e.tool_name === 'ExitPlanMode' ? 'plan' : 'permission',
    rules: (e.permission_suggestions ?? []).filter(s => s.type === 'addRules' && s.behavior === 'allow').flatMap(s => s.rules),
    at: await $.clock.now(),
  }
  const open = { closed: '' }
  requests.set(id, open)
  let r = await post($, '/plugin/request', { session: sid, request })
  while (r?.wait && !open.closed) r = await post($, '/plugin/request', { session: sid, id })
  requests.delete(id)
  const reply = open.closed ? null : r?.answer
  if (!reply) return null
  void post($, '/plugin/request/close', { session: sid, id, by: 'steerbar' })
  return { decision: decide(e, reply) }
}

function decide(e, reply) {
  const suggested = (e.permission_suggestions ?? []).filter(s => s.type === 'addRules' && s.behavior === 'allow')
  switch (reply.action) {
    case 'once':
      return { behavior: 'allow', updatedInput: e.tool_input }
    case 'session':
      return { behavior: 'allow', updatedInput: e.tool_input, updatedPermissions: suggested.map(s => ({ ...s, destination: 'session' })) }
    case 'always':
      return { behavior: 'allow', updatedInput: e.tool_input, updatedPermissions: suggested.map(s => ({ ...s, destination: 'localSettings' })) }
    case 'answer':
      return { behavior: 'allow', updatedInput: { ...e.tool_input, answers: reply.answers } }
    default:
      return { behavior: 'deny', message: reply.text || 'La persona ha denegado este permiso desde Steerbar.' }
  }
}

function closeRequest($, id, by) {
  const open = requests.get(id)
  if (!open || open.closed) return
  open.closed = by
  void post($, '/plugin/request/close', { session: sid, id, by })
}

/* ---------- Eventos de Claude Code ---------- */

export function register(on) {
  on('session.start', async ($, e, next) => {
    const r = await next(e)
    await begin($).catch(() => {})
    void connect($)
    $.clock.every(TICK_MS, async () => {
      await follow($)
      ended = ''             // if it is still the same in a while, it hasn't changed
      if (!link) await connect($)
      else if ([...agents.values()].some(a => !a.end)) await syncAgents($)
      // Claude Code only reports at the end of a turn, and it also spends halfway through and a little later
      if (link) spend($, (await $.session.usage()).cost)
    })
    return r
  })

  on('session.end', async ($, e, next) => {
    if (e.reason === 'clear' || e.reason === 'resume') {   // the process carries on with another conversation
      sid = listening = ''
      ended = e.sessionId
      visible = false
    }
    await post($, '/plugin/bye', { session: e.sessionId, reason: e.reason })
    return next(e)
  })

  on('classic.SessionStart', ($, e, next) => {
    named = { id: e.session_id, title: e.session_title }
    if (e.session_title && e.session_id === sid) change($, { title: e.session_title })
    return next(e)
  })

  on('classic.UserPromptSubmit', ($, e, next) => {
    if (e.session_title) change($, { title: e.session_title })
    return next(e)
  })

  on('session.state', async ($, e, next) => {
    await follow($)
    if (e.status !== 'waiting') for (const id of requests.keys()) closeRequest($, id, 'app')
    change($, { status: e.status, waitingFor: e.waitingFor ?? '' })
    if (e.status === 'waiting' && state.pace.phase) await phase($, 'you')
    else if (state.pace.phase === 'you') await phase($, 'tool')
    return next(e)
  })

  on('session.measure', async ($, e, next) => {
    await measure($, e)
    return next(e)
  })

  on('turn.start', async ($, e, next) => {
    if (e.agentId) {
      agentBack($, e.agentId)
      return next(e)
    }
    ended = ''
    await follow($)
    const at = await $.clock.now()
    // A workflow carries on behind the conversation: while it lasts, it keeps count of the ones that have
    // finished
    const going = new Set([...agents.values()].filter(a => a.run && !a.end).map(a => a.run.id))
    for (const [id, a] of agents) if (a.end && !going.has(a.run?.id)) agents.delete(id)
    live = { turn: e.turnId, text: '', from: 0, sent: 0 }
    answer = ''
    visible = true
    state.pace.spent = {}
    if (!unfinished(state.tasks)) state.tasks = []   // un plan acabado es del encargo anterior
    await phase($, 'wait')
    change($, {
      turn: { id: e.turnId, at, end: 0, reason: '' }, model: await $.session.model(),
      agents: [...agents.values()], tasks: state.tasks, ...(state.title ? {} : { title: clip(e.text, 90) }),
    })
    void present($)
    return next(e)
  })

  on('turn.step', async function* ($, e, next) {
    const run = next(e), main = !e.agentId
    const pen = newPen(`${e.agentId ?? ''}/${e.turnId}/${e.index}`, await $.clock.now())
    let block = -1
    pens.set(pen.id, pen)
    if (main) await phase($, 'wait')
    try {
      while (true) {
        const { value, done } = await run.next()
        if (done) {
          if (main && value.answer) answer = value.answer
          stepDone(state.pace, pen, value.usage?.output_tokens ?? 0, await $.clock.now())
          if (main) await phase($, value.toolUses.length ? 'tool' : 'wait')
          else change($, { pace: state.pace })
          return value
        }
        const kind = doing(pen, value)
        if (kind !== pen.kind) {
          turnPen(pen, kind, await $.clock.now())
          if (main) await phase($, kind)
        }
        pen.chars += value.kind === 'text' ? value.text.length : value.kind === 'input' ? value.json.length : 0
        if (main && value.kind === 'text') {
          if (value.index !== block) {
            if (live.text) live.text += block < 0 ? '\n\n' : '\n'
            if (block < 0) live.from = live.text.length
            block = value.index
          }
          if (live.text.length < MAX_TEXT) live.text += value.text
        }
        showPens($)
        yield value
      }
    } finally {
      pens.delete(pen.id)
      showPens($)
    }
  })

  on('turn.complete', async ($, e, next) => {
    const at = await $.clock.now()
    if (e.agentId) {
      if (agents.get(e.agentId)?.run) agentEnded($, e.agentId, { answer: 'completed', aborted: 'stopped' }[e.reason] ?? 'failed', at)
      else void syncAgents($)
      return next(e)
    }
    const left = state.tools.some(t => !t.end && !t.agent)
    await phase($, '')
    change($, {
      turn: { ...state.turn, id: e.turnId, end: at, reason: e.reason },
      ...(e.reason === 'aborted' ? {} : { final: { text: answer || e.answer, at } }),
      ...(left ? { tools: state.tools.map(t => (t.end || t.agent ? t : { ...t, status: 'stopped', end: at })) } : {}),
    })
    // Aquí es donde Claude Code puede recargar el plugin: el final sale antes, sin hacer esperar
    await Promise.race([flush($).then(() => flush($)), new Promise(done => $.clock.after(300, done))])
    return next(e)
  })

  on('tool.check', async ($, e, next) => {
    const r = await next(e)
    if (e.tool_use_id) toolAsked($, e, r.decision, await $.clock.now())
    return r
  })

  // Un permiso concedido en Claude se nota aquí, justo antes de ejecutarse
  on('tool.run', { tool: ['Bash', 'PowerShell', 'Edit', 'Write', 'NotebookEdit'] }, ($, e, next) => {
    closeRequest($, e.tool_use_id, 'app')
    return next(e)
  })

  // From a workflow only its name is needed: its script doesn't leave this place
  on('tool.run', { tool: 'Workflow' }, async ($, e, next) => {
    const r = await next(e), { runId, workflowName } = r?.result ?? {}
    if (runId && typeof workflowName === 'string') nameFlow($, runId, clip(workflowName, 90))
    return r
  })

  // Resumir la conversación para que quepa tarda un rato, y mientras tanto no se ve que haga otra cosa. Lo que adelanta
  // por si acaso y lo de los subagentes no hacen esperar a nadie. Un Claude Code antiguo no tiene este aviso.
  try {
    on('session.compact', async ($, e, next) => {
      if (e.agentId || e.trigger === 'precompute') return next(e)
      change($, { folding: true })
      try { return await next(e) } finally { change($, { folding: false }) }
    })
  } catch { /* se queda sin saberlo */ }

  // In case one wasn't heard finishing: if no workflow is running when it stops, neither are its agents
  on('classic.Stop', async ($, e, next) => {
    if (e.background_tasks?.every(t => t.type !== 'workflow')) {
      const at = await $.clock.now()
      for (const [id, a] of agents) if (a.run && !a.end) agentEnded($, id, 'completed', at)
    }
    return next(e)
  })

  // Mientras Claude mira la pantalla o mueve el ratón, Steerbar se aparta: ni sale en su captura
  // ni se lleva un clic que iba para otra ventana
  on('tool.run', { tool: SCREEN }, async ($, e, next) => {
    await post($, '/plugin/aside', { session: sid, id: e.tool_use_id, on: true })
    try { return await next(e) } finally { void post($, '/plugin/aside', { session: sid, id: e.tool_use_id, on: false }) }
  })

  on('session.append', { door: 'tool-result' }, ($, e, next) => {
    void toolResult($, e).catch(() => {})
    return next(e)
  })

  on('agent.spawn', async ($, e, next) => {
    const r = await next(e)
    if (r?.agentId) {
      // `run`: the workflow that launched it, either itself or through another of its agents
      const id = e.workflow?.runId, run = id ? { id, name: flows.get(id) ?? '' } : agents.get(e.parentAgentId)?.run
      agents.set(r.agentId, { ...agents.get(r.agentId), id: r.agentId, type: e.subagentType, name: e.description || e.subagentType, parent: e.parentAgentId ?? '', at: await $.clock.now(), status: 'running', end: 0, ...(run ? { run } : {}) })
      showAgents($)
    }
    return r
  })

  on('agent.report', async ($, e, next) => {
    agentEnded($, e.agentId, e.status, await $.clock.now())
    return next(e)
  })

  on('classic.PermissionRequest', async ($, e, next) => (await ask($, e)) ?? next(e))
}
