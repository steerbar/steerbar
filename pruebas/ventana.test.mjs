// Lo que solo está en una ventana, como el chat normal de ChatGPT o un proyecto de Claude: lo que se
// ve en ella llega a la tarjeta y lo que le escribes llega a su cuadro
import { test, before, after } from 'node:test'
import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { montar } from './banco.mjs'
import { simularClaude, simularVentana } from './ventana-simulada.mjs'

const { chromium } = await import(process.env.STEERBAR_PLAYWRIGHT ?? 'playwright')
let navegador
before(async () => { navegador = await chromium.launch({ executablePath: process.env.STEERBAR_CHROMIUM }) })
after(() => navegador?.close())

const VIEJA = { titulo: 'Un faro', mensajes: [[true, 'hola'], [false, '¡Hola! ¿Qué te cuento?']] }

/* Dos agentes de plugins, para que la barra tenga cuatro */
const PLUGINS = [['hermes', 'Hermes', '#c098ff'], ['pi', 'Pi', '#f1be58']]

async function abrir(t, alPrincipio, preparar, app = 'ChatGPT', plugins = []) {
  const b = await montar({ guiones: [] }), archivo = path.join(b.base, 'ventana.json'), ventana = (app === 'Claude' ? simularClaude : simularVentana)(archivo)
  ventana.poner(alPrincipio)
  preparar?.(path.join(b.casa, '.codex'))
  for (const uno of plugins) b.ponerAgente(...uno)
  const hud = await b.abrirHud({ STEERBAR_VENTANA: archivo })
  const pagina = await navegador.newPage({ viewport: { width: 494, height: 800 } }), fallos = []
  pagina.on('pageerror', e => fallos.push(e.message))
  pagina.on('console', m => { if (m.type() === 'error') fallos.push(m.text()) })
  t.after(async () => {
    if (process.env.FOTOS) await pagina.screenshot({ path: path.join(process.env.FOTOS, t.name.replace(/\W+/g, '-') + '.png') })
    await pagina.close()
    await b.desmontar()
    assert.deepEqual(fallos, [], 'la página no da errores')
  })
  await pagina.goto(`${hud.origin}/#${hud.clave}`)
  await pagina.locator('#face').hover()
  await pagina.locator('#' + app.toLowerCase()).click()
  await pagina.locator('#stage:not(.closed)').waitFor()
  for (const [id] of plugins) await pagina.locator('#app-' + id).waitFor({ state: 'attached' })
  return {
    b, hud, pagina, ventana,
    ve: (sitio, texto) => pagina.locator(sitio, { hasText: texto }).waitFor({ timeout: 8000 }),
    async hasta(cual) {
      await pagina.waitForFunction(cual => document.querySelector('#status').title === cual, cual, { timeout: 8000 })
    },
    async escribir(texto) { await pagina.locator('#core').hover(); await pagina.locator('#input').fill(texto); await pagina.keyboard.press('Enter') },
  }
}

test('Instant se ve en directo leyendo su ventana', async t => {
  const { hud, pagina, ventana, ve, hasta } = await abrir(t, VIEJA)
  await ve('#project', 'Un faro')
  await hasta('En reposo')
  assert.equal(await pagina.locator('#said').isVisible(), false, 'lo que ya estaba contestado no es una novedad')

  const cuento = 'Había una vez un faro que llevaba años apagado.', pedido = [...VIEJA.mensajes, [true, 'cuéntame uno']]
  ventana.poner({ trabaja: true, mensajes: pedido })
  await hasta('Pensando')
  ventana.poner({ mensajes: [...pedido, [false, cuento]] })
  await hasta('Escribiendo')
  await ve('#said', 'llevaba años apagado')
  assert.equal(ventana.hechos().length, 0, 'a la vista no hay que despertarla')
  ventana.poner({ oculta: true, mensajes: [...pedido, [false, cuento + '\n\nHasta que una noche']] })
  await ventana.hasta('despierta')
  await ve('#said', 'Hasta que una noche')
  if (process.env.FOTOS) await pagina.screenshot({ path: path.join(process.env.FOTOS, 'instant-directo.png') })
  ventana.poner({ trabaja: false, titulo: 'El faro apagado', mensajes: [...pedido, [false, cuento + '\n\nHasta que una noche se encendió.']] })
  await hasta('Terminado')
  await ve('#heading', 'Listo')
  await ve('#detail', 'una noche se encendió')
  await pagina.locator('#said').waitFor({ state: 'hidden', timeout: 1500 })
  await ve('#project', 'El faro apagado')
  assert.equal(hud.sesiones.size, 1, 'ponerle título no la convierte en otra')

  // Al pasar a otra ya acabada no dice que acabe de terminar
  ventana.poner({ titulo: 'Recetas', mensajes: [[true, 'pan'], [false, 'Harina, agua y sal.']] })
  await ve('#project', 'Recetas')
  await hasta('En reposo')
  await pagina.locator('#said').waitFor({ state: 'hidden' })
  // Una de Codex se sigue por sus archivos, y con la ventana cerrada no hay nada que enseñar
  ventana.poner({ modo: 'Codex' })
  await ve('#msg', 'Abre la ventana de ChatGPT')
  ventana.poner({ modo: 'ChatGPT' })
  await ve('#project', 'Recetas')
  ventana.poner({ cerrada: true })
  await ve('#msg', 'Abre la ventana de ChatGPT')
})

test('a Instant se le escribe desde aquí', async t => {
  const { pagina, ventana, ve, hasta, escribir } = await abrir(t, VIEJA)
  await ve('#project', 'Un faro')
  await escribir('cuéntame uno\nde miedo')
  assert.equal(await ventana.hasta('escribe'), 'cuéntame uno\nde miedo')
  ventana.poner({ borrador: 'cuéntame uno\nde miedo' })
  assert.equal(await ventana.hasta('pulsa'), 'Enviar', 'el de hablar no se toca')
  const pedido = [...VIEJA.mensajes, [true, 'cuéntame uno de miedo']]
  ventana.poner({ borrador: '', trabaja: true, mensajes: pedido })
  await ve('#msg', 'Entregado')
  await hasta('Pensando')

  // Mientras contesta, espera a que acabe
  ventana.olvidar()
  await escribir('y otro')
  await ve('#msg', 'cuando acabe este turno')
  assert.deepEqual(ventana.hechos(), [])
  ventana.poner({ trabaja: false, mensajes: [...pedido, [false, 'Había un pozo.']] })
  assert.equal(await ventana.hasta('escribe'), 'y otro')
  ventana.poner({ borrador: 'y otro' })
  await ventana.hasta('pulsa')
  ventana.poner({ borrador: '', trabaja: true, mensajes: [...pedido, [false, 'Había un pozo.'], [true, 'y otro']] })
  await hasta('Pensando')
  ventana.poner({ trabaja: false, mensajes: [...pedido, [false, 'Había un pozo.'], [true, 'y otro'], [false, 'Y una cuerda.']] })
  await hasta('Terminado')

  // Lo que tengas a medias allí no se toca
  ventana.olvidar()
  ventana.poner({ borrador: 'estaba escribiendo' })
  await pagina.waitForTimeout(1200)
  await escribir('una más')
  await ve('#msg', 'a medio escribir')
  assert.equal(await pagina.locator('#input').inputValue(), 'una más', 'lo que no llega no se pierde')
  assert.deepEqual(ventana.hechos(), [])
})

test('una conversación quieta sigue ahí', async t => {
  const { hud, ve } = await abrir(t, VIEJA)
  await ve('#project', 'Un faro')
  await new Promise(r => setTimeout(r, 13000))
  assert.deepEqual([...hud.sesiones.values()].map(s => s.online), [true])
})

test('Guardian no genera pestaña, no interrumpe el borrador y no entrega su JSON como resultado', async t => {
  const parent = '01a2a14d-2a71-7d81-a573-6ab7a892b461'
  const child = '01a2a14d-2a71-7d81-a573-6ab7a892b462'
  const orphan = '01a2a14d-2a71-7d81-a573-6ab7a892b463'
  const aux = '01a2a14d-2a71-7d81-a573-6ab7a892b464'
  let base
  const pathOf = id => path.join(base, 'sessions/2026/12/23', 'rollout-2026-12-23T06-08-38-' + id + '.jsonl')
  const row = (type,payload) => JSON.stringify({timestamp:new Date().toISOString(),type,payload}) + '\n'
  const event = (id,type,extra) => fs.appendFileSync(pathOf(id),row('event_msg',{type,turn_id:'t-'+id,...extra}))
  function start(id,name,more) {
    fs.mkdirSync(path.dirname(pathOf(id)), {recursive:true})
    fs.mkdirSync(path.join(base,'thread-writer-locks'), {recursive:true})
    fs.writeFileSync(pathOf(id),row('session_meta',{id,cwd:'C:\\prueba',...more}))
    event(id,'task_started')
    fs.appendFileSync(path.join(base,'session_index.jsonl'),JSON.stringify({id,thread_name:name})+'\n')
    fs.writeFileSync(path.join(base,'thread-writer-locks',id+'.lock'),'')
  }
  const {pagina:p,hud,ve}=await abrir(t,{modo:'Codex',titulo:'La tarea principal',mensajes:[]},casa=>{
    base=casa
    start(parent,'La tarea principal',{source:'vscode'})
    start(orphan,'Guardian review',{thread_source:'guardian_review'})
  })
  p.setDefaultTimeout(5200)
  await ve('.tab.on','La tarea principal')
  await p.locator('#core').hover()
  await p.locator('#input').fill('Esto lo estaba escribiendo')
  start(aux,'Ayuda',{parent_thread_id:parent,source:{subagent:{thread_spawn:{agent_path:'/root/diseño'}}}})
  start(child,'Guardian review',{parent_thread_id:aux,thread_source:'guardian_review',source:{subagent:{other:'guardian'}}})
  const raw='{"risk_level":"low","outcome":"allow","rationale":"interno"}'
  event(child,'agent_message',{message:raw})
  await hud.hasta(h=>h.sesiones.get(parent)?.agents?.some(a=>a.review&&!a.end),'revisión anidada activa')
  await p.locator('#usage').hover()
  await p.locator('#agents').click()
  await ve('#detail','Revisión automática en curso')
  await ve('#detail','diseño')
  await ve('#heading','Subagentes activos: 1')
  event(child,'task_complete',{last_agent_message:raw})
  event(orphan,'task_complete',{last_agent_message:raw})
  await ve('#detail','Revisión automática finalizada')
  if (process.env.FOTOS) await p.screenshot({path:path.join(process.env.FOTOS,'Steerbar-subagentes.png'),animations:'disabled'})
  await p.locator('#close').click()
  assert.deepEqual([...hud.sesiones.keys()],[parent])
  assert.equal(await p.locator('.tab').count(),1)
  assert.equal(await p.locator('#input').inputValue(),'Esto lo estaba escribiendo')
  assert.equal(await p.locator('#approvals').isVisible(),false)
  assert.equal(await p.locator('body').innerText().then(s=>s.includes('risk_level')),false)
  assert.equal(await p.evaluate(()=>result),null)
  await p.locator('#input').fill('')
  await p.locator('#input').blur()
  event(aux,'task_complete',{last_agent_message:'Hecho por el auxiliar'})
  event(parent,'task_complete',{last_agent_message:'Respuesta legítima sobre risk_level'})
  await ve('#detail','Respuesta legítima sobre risk_level')
  assert.equal((await p.locator('#detail').innerText()).includes('interno'),false)
})

test('las solicitudes auxiliares tienen pestaña propia y responden solo a la petición elegida', async t => {
  const {pagina:p,ve}=await abrir(t,VIEJA)
  p.setDefaultTimeout(4500)
  await ve('.tab.on','Un faro')
  await p.locator('#core').hover()
  await p.locator('#input').fill('Mi borrador')
  await p.evaluate(()=>{
    const send = api
    window.answers=[]
    api=async (url,body)=>{
      if(url!=='/ui/answer') return send(url,body)
      window.answers.push(body)
      return {ok:true}
    }
    const parent=shown(app)
    parent.agents=[{id:'a',name:'Pruebas',status:'running',at:Date.now(),end:0}]
    const ask=(id,session,agent,command)=>receive({type:'request',request:{id,session,agent,kind:'permission',app:'chatgpt',tool:'Bash',input:{command}}})
    ask('uno',parent.id,'a','echo accion uno')
    ask('dos','hijo-aun-sin-datos',null,'echo accion dos')
  })
  await ve('#approvals','2')
  await ve('.tab.on','Un faro')
  assert.equal(await p.locator('#msg .acts').count(),0)
  assert.equal(await p.locator('#face').getAttribute('data-mood'),'permission')
  assert.equal(await p.locator('#input').inputValue(),'Mi borrador')
  await p.locator('#approvals').click()
  await ve('#detail .cmd','echo accion uno')
  await ve('#detail .request-source','Pruebas')
  assert.equal(await p.locator('#detail .yes').evaluate(b=>!!b.closest('[inert]')),true)
  await p.locator('#usage').hover()
  await p.locator('#final').click({trial:true,timeout:2500})
  await p.locator('#core').hover()
  await p.locator('#context-menu').waitFor({state:'hidden'})
  if (process.env.FOTOS) {
    await p.locator('#detail .awake').waitFor()
    await p.screenshot({path:path.join(process.env.FOTOS,'Steerbar-solicitudes.png'),animations:'disabled'})
  }
  assert.deepEqual(await p.evaluate(()=>window.answers),[])
  await p.locator('.request-nav button').last().click()
  await ve('#detail .cmd','echo accion dos')
  await p.locator('#detail .awake .deny').click()
  assert.deepEqual(await p.evaluate(()=>window.answers),[{request:'dos',answer:{action:'deny'}}])
  await p.evaluate(()=>receive({type:'closed',request:'dos',by:'steerbar'}))
  await ve('#detail .cmd','echo accion uno')
  await p.locator('#detail .awake .yes').click()
  assert.deepEqual(await p.evaluate(()=>window.answers.at(-1)),{request:'uno',answer:{action:'once'}})
  await p.evaluate(()=>receive({type:'closed',request:'uno',by:'steerbar'}))
  await p.locator('#approvals').waitFor({state:'hidden'})
  await p.locator('#detail').waitFor({state:'hidden'})
  assert.equal(await p.locator('#input').inputValue(),'Mi borrador')
  assert.equal(await p.locator('.tab').count(),1)
  assert.equal(await p.evaluate(()=>window.answers.length),2)
})

test('el permiso que llega antes que su conversación acaba en ella', async t => {
  const { pagina: p, ve } = await abrir(t, VIEJA)
  p.setDefaultTimeout(4500)
  await ve('.tab.on', 'Un faro')
  await p.evaluate(() => {
    window.pide = (id, session) => receive({ type: 'request', request: { id, session, agent: null, kind: 'permission', app: 'chatgpt', tool: 'Bash', input: { command: 'echo ' + id } } })
    window.llega = id => receive({ type: 'session', session: id, online: true, set: { app: 'chatgpt', project: 'juego', name: 'La nueva', status: 'busy', tools: [], agents: [], tasks: [], images: [], limits: [], turn: { id: 't', at: Date.now(), end: 0, reason: '' } } })
    window.pide('uno', 'recien')
  })
  await ve('#approvals', '1')
  assert.equal(await p.locator('#msg .acts').count(), 0, 'todavía no se sabe de quién es')
  await p.evaluate(() => window.llega('recien'))
  await p.locator('#approvals').waitFor({ state: 'hidden' })
  await ve('.tab.on', 'La nueva')
  await ve('#msg .cmd', 'echo uno')
  await ve('#status', 'Necesita tu permiso')

  // El que ya estás mirando no se te mueve
  await p.evaluate(() => window.pide('dos', 'otra'))
  await p.locator('#approvals').click()
  await ve('#detail .cmd', 'echo dos')
  await p.evaluate(() => window.llega('otra'))
  await p.waitForTimeout(300)
  await ve('#detail .cmd', 'echo dos')
  await ve('#approvals', '1')
})

test('otra solicitud no interrumpe la respuesta escrita a un subagente', async t => {
  const {pagina:p,ve}=await abrir(t,VIEJA)
  p.setDefaultTimeout(4500)
  await ve('.tab.on','Un faro')
  await p.locator('#input').fill('Mensaje principal')
  await p.evaluate(()=>{
    const send=api
    window.answers=[]
    api=async (url,body)=>{
      if(url!=='/ui/answer') return send(url,body)
      window.answers.push(body)
      return {ok:true}
    }
    window.ask=id=>receive({type:'request',request:{id,session:shown(app).id,agent:id,kind:'question',app:'chatgpt',input:{questions:[{question:'¿Qué color?'}]}}})
    window.ask('primera')
  })
  await p.locator('#approvals').click()
  const field=p.locator('#detail textarea.alias')
  await field.fill('Azl')
  await field.evaluate(b=>b.setSelectionRange(2,2))
  await p.evaluate(()=>window.ask('segunda'))
  await ve('#approvals','2')
  await p.keyboard.type('u')
  assert.equal(await field.inputValue(),'Azul')
  await p.locator('.request-nav button').last().click()
  await p.locator('textarea[data-request="segunda"]').waitFor()
  assert.equal(await field.inputValue(),'')
  await field.fill('Rojo')
  await p.locator('.request-nav button').first().click()
  await p.locator('textarea[data-request="primera"]').waitFor()
  assert.equal(await field.inputValue(),'Azul')
  await p.getByText('Enviar respuesta',{exact:true}).click()
  assert.deepEqual(await p.evaluate(()=>window.answers),[{request:'primera',answer:{action:'answer',answers:{'¿Qué color?':'Azul'}}}])
  await p.evaluate(()=>receive({type:'closed',request:'primera',by:'steerbar'}))
  await ve('#approvals','1')
  assert.equal(await field.inputValue(),'Rojo')
  assert.equal(await p.locator('#input').inputValue(),'Mensaje principal')
})

test('los diez gestos de la cara coinciden con el editor y respetan el movimiento reducido', async t => {
  const {pagina:p,ve}=await abrir(t,VIEJA)
  await ve('.tab.on','Un faro')
  const editor=await navegador.newPage()
  t.after(()=>editor.close())
  await editor.goto(new URL('../diseno/expresiones.html',import.meta.url).href)
  const gestos=await editor.evaluate(()=>states.map(([id,,ms],i)=>{
    const n=Math.ceil(ms*.06)
    return {id,ms,poses:Array.from({length:n},(_,f)=>[f/n,[0,1,2].map(j=>shape(i,f/n,j))])}
  }))
  assert.equal(gestos.length,10)
  const fallos=await p.evaluate(gestos=>{
    const rects=[...document.querySelectorAll('#face g rect')]
    if(rects.length!==3)return ['Se requieren tres trazos']
    const issues=[]
    FaceMotion.show('working') // Interrumpe el guiño al abrir la barra.
    for (const {id,ms,poses} of gestos) {
      FaceMotion.show(id)
      for (const [j,rect] of rects.entries()) {
        const a=rect.getAnimations()[0]
        if(!a || Math.abs(a.effect.getTiming().duration-ms)>.001){issues.push([id,j,'duración',a?.effect.getTiming().duration,document.hidden,matchMedia('(prefers-reduced-motion: reduce)').matches]);continue}
        a.pause()
        for(const [f,pose] of poses){
          a.currentTime=ms*f
          const css=getComputedStyle(rect)
          const v=['x','y','width','height','rx','ry'].map(k=>parseFloat(css[k]))
          const ref=[...pose[j],pose[j][4]]
          if(!v.every((x,k)=>Math.abs(x-ref[k])<.05)){issues.push([id,j,f,v,ref]);break}
        }
      }
    }
    FaceMotion.show('working')
    return issues.slice(0,2)
  },gestos)
  assert.deepEqual(fallos,[])
  await p.emulateMedia({reducedMotion:'reduce'})
  await p.waitForFunction(()=>!document.querySelector('#face g rect').getAnimations().length)
  assert.deepEqual(await p.locator('#face g rect').evaluateAll(rs=>rs.map(r=>{
    const css=getComputedStyle(r)
    return ['x','y','width','height','rx'].map(k=>parseFloat(css[k]))
  })),[[4,10,34,17,8.5],[62,10,34,17,8.5],[46,34,34,17,8.5]])
})

test('una conversación antigua de Codex sale mientras la tienes delante', async t => {
  const id = '01a2a14d-2a71-7d81-a573-6ab7a892b467', codex = titulo => ({ modo: 'Codex', titulo, mensajes: [[true, 'x'], [false, 'y']] })
  const { ve, hud, ventana } = await abrir(t, codex('Otra cosa'), casa => {
    const fila = (type, payload) => JSON.stringify({ timestamp: '2026-12-01T10:00:00.000Z', type, payload }) + '\n'
    const poner = (archivo, texto) => { fs.mkdirSync(path.dirname(path.join(casa, archivo)), { recursive: true }); fs.writeFileSync(path.join(casa, archivo), texto) }
    poner(`sessions/2026/12/23/rollout-2026-12-23T06-08-38-${id}.jsonl`, fila('session_meta', { id, cwd: 'C:\\juego' }) + fila('event_msg', { type: 'task_started', turn_id: 't1' }) + fila('event_msg', { type: 'agent_message', message: 'Arreglado.' }) + fila('event_msg', { type: 'task_complete', turn_id: 't1', last_agent_message: 'Arreglado.' }))
    poner(`thread-writer-locks/${id}.lock`, '')
    poner('session_index.jsonl', JSON.stringify({ id, thread_name: 'Arregla el juego' }) + '\n')
  })
  await ve('#msg', 'Abre la ventana de ChatGPT')
  assert.equal(hud.sesiones.size, 0)
  ventana.poner(codex('Arregla el juego'))
  await ve('#project', 'Arregla el juego')
  ventana.poner(codex('Otra cosa'))
  await hud.hasta(() => !hud.sesiones.get(id).online, 'que deje de enseñarla')
})

test('un hilo de un proyecto de Claude sale en la tarjeta, y se le escribe', async t => {
  const plan = [['Done', 'Compilar'], ['In progress', 'Probar']], antes = [[true, '¿cómo va?'], [false, 'Voy a probarlo.'], plan]
  const { hud, pagina, ventana, ve, hasta, escribir } = await abrir(t, { mensajes: antes, trabaja: 'Percolating…' }, undefined, 'Claude')
  await ve('#project', 'Construir Steerbar')
  await hasta('Pensando')
  await ve('#tasks', 'Probar')
  ventana.poner({ trabaja: 'Compilar la versión' })
  await hasta('Compilar la versión')
  const uso = texto => pagina.waitForFunction(texto => { const e = document.querySelector('#spent'); return texto ? !e.hidden && e.ariaLabel.startsWith(texto) : e.hidden }, texto, { timeout: 8000 })
  await uso('12 % de tu sesión de 5 horas')
  ventana.poner({ uso: 'Weekly · all models: 88%' })
  await uso('88 % de tu límite semanal')
  assert.deepEqual([...hud.sesiones.values()].map(s => [s.name, s.project]), [['Construir Steerbar', 'steerbar']], 'el chat del proyecto, si no se mueve, no sale')

  // Trabajando también admite mensajes, y van al cuadro del hilo
  await escribir('date prisa')
  assert.equal(await ventana.hasta('escribe en 1'), 'date prisa')
  ventana.poner({ borrador: 'date prisa' })
  assert.equal(await ventana.hasta('pulsa'), 'Send')
  await hasta('Compilar la versión')
  ventana.poner({ borrador: '', mensajes: [...antes, [true, 'date prisa']] })
  await ve('#msg', 'Entregado')
  ventana.poner({ mensajes: [...antes, [true, 'date prisa'], [false, 'Funciona. **Ya está.**']] })
  await ve('#said', 'Funciona.')
  ventana.poner({ trabaja: '' })
  await hasta('Terminado')
  await ve('#detail', 'Funciona.')

  // En otra conversación, la del hilo deja de salir
  ventana.poner({ titulo: 'Otra', mensajes: [[false, 'Nada']] })
  await ve('#project', 'Otra')
})

/* Una conversación que llega por otro lado, contada directamente a la página */
const contar = pagina => (id, set, online = true) => pagina.evaluate(m => receive(m), { type: 'session', session: id, online, set })
const TRABAJA = { status: 'busy', turn: { id: 'turno', at: 1, end: 0 } }

test('minimizada, una petición de otra aplicación aparece y conserva el borrador', async t => {
  const { pagina, ve } = await abrir(t, VIEJA)
  await ve('#project', 'Un faro')
  await pagina.locator('#core').hover()
  await pagina.locator('#input').fill('lo que estaba escribiendo')
  await pagina.locator('#hide').click()
  await pagina.locator('#face').waitFor()
  await contar(pagina)('prueba', { app: 'claude', name: 'Pendiente', ...TRABAJA })
  await pagina.evaluate(() => receive({ type: 'request', request: { id: 'espera', session: 'prueba', kind: 'permission', tool: 'Bash', input: { command: 'echo prueba' } } }))
  await ve('#msg .cmd', 'echo prueba')
  assert.equal(await pagina.locator('.yes').isVisible(), true)
  assert.equal(await pagina.locator('#input').evaluate(e => document.activeElement === e), false)
  await pagina.locator('#core').hover()
  await pagina.locator('#chatgpt').click()
  assert.equal(await pagina.locator('#input').inputValue(), 'lo que estaba escribiendo')
})

test('cerrar pestañas en línea las excluye de Automático y la lista permite recuperarlas', async t => {
  const { pagina, ve } = await abrir(t, VIEJA)
  await ve('#project', 'Un faro')
  const llega = contar(pagina)
  await llega('otra', { app: 'chatgpt', name: 'Otra', ...TRABAJA })
  await ve('.tab.on', 'Otra')
  await pagina.locator('.tab.on .look').click({ button: 'middle' })
  await ve('.tab.on', 'Un faro')
  await llega('otra', TRABAJA)
  await pagina.locator('.tab.on').hover()
  await pagina.locator('.tab.on .shut').click()
  await ve('#msg', 'Ver conversaciones')
  assert.equal(await pagina.locator('.tab').count(), 0)
  await pagina.locator('#msg button').click()
  await pagina.locator('#detail .entry', { hasText: 'Otra' }).click()
  await ve('.tab.on', 'Otra')
  assert.equal(await pagina.locator('.tab').count(), 1)
  await pagina.evaluate(() => receive({ type: 'request', request: { id: 'oculta', session: [...sessions.keys()].find(id => id.startsWith('ventana-')), kind: 'permission', tool: 'Bash', input: { command: 'echo oculta' } } }))
  await ve('#msg .cmd', 'echo oculta')
  await ve('.tab.on', 'Un faro')
})

test('la carga se sustituye por la actividad y el último paso solo aparece una vez', async t => {
  const { pagina, ve, hasta } = await abrir(t, VIEJA)
  const llega = contar(pagina)
  const paso = { id: 'paso', name: 'Paso', input: { description: 'Ejecutando 7 comandos' }, turn: 'turno', at: 1, end: 0 }
  await llega('en-curso', { app: 'chatgpt', name: 'Portada', ...TRABAJA, stale: true, tools: [paso] })
  await ve('#msg .loading', 'Empezando…')
  assert.equal(await pagina.locator('.loading i').count(), 3)
  await llega('en-curso', { stale: false })
  await hasta('Ejecutando 7 comandos')
  await ve('#status', 'Ejecutando 7 comandos')
  assert.equal(await pagina.getByText('Ejecutando 7 comandos', { exact: true }).count(), 1)
  assert.equal(await pagina.locator('#msg .loading').isVisible(), false)
  await llega('en-curso', { tools: [{ ...paso, end: 20 }] })
  await ve('#tasks', 'Ejecutando 7 comandos')
})

test('sin plugins, la barra ofrece Claude y ChatGPT y nada más', async t => {
  const { pagina, hud } = await abrir(t, VIEJA)
  await pagina.locator('#core').hover()
  await pagina.locator('#stage.open').waitFor()
  assert.deepEqual(hud.historia[0].addons, { agents: [], all: [], skin: null, chosen: '' })
  const botones = await pagina.locator('#apps button:visible').evaluateAll(bs => bs.map(b => b.id))
  assert.deepEqual(botones, ['claude', 'chatgpt'])
})

test('sin ratón quedan la cara y el proveedor activo, y el fondo cubre hasta el último agente', async t => {
  const { pagina, ve } = await abrir(t, VIEJA, null, 'ChatGPT', PLUGINS)
  const botones = () => pagina.locator('#rail button:visible').evaluateAll(bs => bs.map(b => b.id))
  const salir = async () => {
    await pagina.mouse.move(2, 2)
    await pagina.locator('#stage:not(.open):not(.closed)').waitFor({ timeout: 3000 })
  }
  await contar(pagina)('activa', { app: 'chatgpt', name: 'Portada', ...TRABAJA })
  await ve('.tab.on', 'Portada')
  await salir()
  assert.deepEqual(await botones(), ['face', 'chatgpt'])
  assert.equal(await pagina.locator('#foot').isVisible(), true)
  await contar(pagina)('otra-app', { app: 'claude', name: 'Pendiente', ...TRABAJA })
  await pagina.evaluate(() => receive({ type: 'request', request: { id: 'permiso', session: 'otra-app', kind: 'permission', tool: 'Bash', input: { command: 'echo prueba' } } }))
  await pagina.locator('#face.waiting[title*="Claude"]').waitFor({ timeout: 3000 })
  assert.deepEqual(await botones(), ['face', 'chatgpt'])
  await pagina.evaluate(() => receive({ type: 'closed', request: 'permiso', session: 'otra-app', by: 'app' }))
  await pagina.locator('#face:not(.waiting)').waitFor({ timeout: 3000 })
  for (const arriba of [false, true]) {
    await pagina.evaluate(up => {
      stage.classList.toggle('arriba', up)
      stage.style.marginTop = up ? '450px' : '26px'
    }, arriba)
    await pagina.locator('#face').hover()
    await pagina.locator('#stage.open').waitFor({ timeout: 3000 })
    assert.deepEqual(await botones(), ['face', 'claude', 'chatgpt', 'app-hermes', 'app-pi', 'usage', 'hide'])
    assert.equal(await pagina.locator('#lower').evaluate(e => getComputedStyle(e).pointerEvents), 'auto')
    assert.ok(await pagina.locator('#rail').evaluate(rail => {
      const fondo = getComputedStyle(rail, '::after'), caja = rail.getBoundingClientRect()
      return fondo.clipPath === 'none' && fondo.backgroundColor === getComputedStyle(document.querySelector('.paper i')).backgroundColor &&
        [...rail.querySelectorAll('button')].filter(b => b.getClientRects().length).every(b => {
          const r = b.getBoundingClientRect()
          return r.top >= caja.top && r.bottom <= caja.bottom
        })
    }))
    await salir()
    assert.deepEqual(await botones(), ['face', 'chatgpt'])
  }
  const otro = 'app-pi'
  await pagina.locator('#core').hover()
  await pagina.locator('#' + otro).click()
  await salir()
  assert.deepEqual(await botones(), ['face', otro])
  await pagina.locator('#face').hover()
  await pagina.locator('#hide').click()
  await pagina.mouse.move(2, 2)
  await pagina.locator('#stage.closed:not(.open)').waitFor()
  assert.deepEqual(await botones(), ['face'])
})

test('pestañas unidas y barra alineada en ambos lados con los accesos del círculo', async t => {
  const { pagina: p, ve } = await abrir(t, VIEJA)
  await contar(p)('larga', { app: 'chatgpt', name: 'Diseño', ...TRABAJA, tasks: Array.from({ length: 12 }, (_, i) => ({ id: String(i), subject: 'Comprobar ' + i, status: 'pending' })) })
  await ve('.tab.on', 'Diseño')
  for (const izquierda of [false, true]) {
    await p.evaluate(left => stage.classList.toggle('izquierda', left), izquierda)
    await p.locator('.tab.on').hover()
    await p.locator('#stage.open').waitFor()
    await p.waitForTimeout(600)
    const medidas = await p.evaluate(() => {
      const rect = s => document.querySelector(s).getBoundingClientRect()
      return [rect('#core').top - rect('.tab.on').bottom, rect('#rail').top - rect('#core').top, rect('#rail').bottom - rect('#core').bottom, rect('#face svg').width]
    })
    assert.ok(medidas[0] <= 0, 'la pestaña sigue pegada incluso al pasar por encima')
    assert.ok(Math.abs(medidas[1]) <= 1 && Math.abs(medidas[2]) <= 1)
    assert.ok(medidas[3] <= 24)
    await p.locator('#usage').hover()
    await p.locator('#context-menu').waitFor({ timeout: 2000 })
    await p.locator('#agents').hover()
    await p.locator('#agents').click()
    await ve('#heading', 'Subagentes')
    await p.locator('#close').click()
    await p.locator('#usage').hover()
    await p.locator('#final').click()
    await ve('#heading', 'En vivo')
    await p.locator('#close').click()
  }
  await p.locator('#usage').hover()
  await p.locator('#usage').click()
  assert.equal(await p.locator('#context-menu').isVisible(), false)
  assert.equal(await p.evaluate(() => panel), 'usage')
  await p.locator('#usage').focus()
  await p.keyboard.press('ArrowDown')
  assert.equal(await p.evaluate(() => document.activeElement.id), 'agents')
  await p.keyboard.press('Escape')
  assert.equal(await p.locator('#context-menu').isVisible(), false)
})

test('el estilo clásico se mantiene al cambiar de proveedor y el acento sigue a cada resultado', async t => {
  const { pagina: p, ve } = await abrir(t, VIEJA, null, 'ChatGPT', PLUGINS)
  const llega = contar(p)
  const negro = 'rgb(9, 9, 9)'
  const panelClasico = async () => {
    const panel = await p.locator('#detail').evaluate(e => {
      const estilo = getComputedStyle(e)
      return [estilo.backgroundColor, estilo.borderRadius, getComputedStyle(e.querySelector('h2')).fontFamily]
    })
    assert.deepEqual(panel, [negro, '24px', await p.locator('body').evaluate(e => getComputedStyle(e).fontFamily)])
  }
  await ve('.tab.on', 'Un faro')
  const acento = { chatgpt: 'rgb(130, 183, 255)', claude: 'rgb(255, 173, 131)', hermes: 'rgb(192, 152, 255)', pi: 'rgb(241, 190, 88)' }
  const fondoBarra = () => p.locator('#rail').evaluate(e => getComputedStyle(e, '::after').backgroundColor)
  const colorAnillo = () => p.locator('#arc').evaluate(e => getComputedStyle(e).stroke)
  for (const id of ['chatgpt', 'claude', 'hermes', 'pi']) {
    await llega(id, { app: id, name: 'Sesión ' + id, ...TRABAJA })
    await p.evaluate(id => { const s = sessions.get(id); go(appOf(s), keyOf(s)) }, id)
    await ve('.tab.on', 'Sesión ' + id)
    await p.locator('.tab.on').hover()
    await p.locator('#stage.open').waitFor()
    assert.equal(await p.locator('#stage').getAttribute('data-app'), id)
    const visual = await p.evaluate(() => {
      const css = selector => getComputedStyle(document.querySelector(selector))
      return {
        icono: css('#apps .on').color, cara: css('#face rect').fill,
        tinta: css('.paper i').backgroundColor, curva: css('.paper i').borderTopLeftRadius,
        sinTrama: css('.paper i').backgroundImage === 'none',
        titulo: css('.project').fontFamily, base: css('body').fontFamily,
        chat: css('.chat').backgroundColor, inferior: css('.lower').backgroundColor,
        pestaña: css('.tab.on').backgroundColor, radio: css('.tab.on').borderTopLeftRadius,
        activa: css('.tab.on').color, inactiva: css('#add').color,
      }
    })
    assert.equal(await fondoBarra(), visual.tinta)
    assert.deepEqual([visual.tinta, visual.inferior, visual.pestaña], [negro, negro, negro])
    assert.equal(visual.titulo, visual.base)
    assert.equal(visual.sinTrama, true)
    assert.equal(visual.curva, '24px')
    assert.equal(visual.radio, '14px')
    assert.equal(visual.chat, 'rgb(28, 28, 28)')
    assert.equal(visual.activa, acento[id])
    assert.equal(visual.cara, 'rgb(255, 255, 255)')
    assert.equal(await colorAnillo(), acento[id])
    assert.notEqual(visual.activa, visual.inactiva)
    assert.equal(visual.icono, acento[id])
    const otro = id === 'claude' ? 'chatgpt' : 'claude'
    await p.locator('#' + otro).hover()
    assert.equal(await p.locator('#' + otro).evaluate(e => getComputedStyle(e).color), acento[otro])
    assert.equal(await fondoBarra(), visual.tinta)
    assert.equal(await colorAnillo(), acento[id])
    await p.locator('#usage').click()
    await ve('#heading', 'Rendimiento')
    await panelClasico()
    assert.equal(await p.locator('#detail').getAttribute('data-app'), id)
    await p.locator('#close').click()
    await p.locator('#usage').hover()
    await p.locator('#final').click()
    await ve('#heading', 'En vivo')
    await panelClasico()
    assert.equal(await p.locator('#detail').getAttribute('data-app'), id)
    await p.locator('#close').click()
  }
  await p.evaluate(() => go(1, keyOf(sessions.get('chatgpt'))))
  await p.locator('#stage[data-app="chatgpt"]').waitFor()
  await llega('claude', { status: 'idle', turn: { id: 'turno', at: 1, end: Date.now(), reason: 'answer' }, final: { text: 'Cambio aplicado.' } })
  await ve('#detail', 'Cambio aplicado.')
  assert.equal(await p.locator('#stage').getAttribute('data-app'), 'chatgpt')
  assert.equal(await p.locator('#detail').getAttribute('data-app'), 'claude')
  await panelClasico()
  assert.equal(await p.locator('#detail .result-actions .link').first().evaluate(e => getComputedStyle(e).color), acento.claude)
  assert.equal(await fondoBarra(), negro)
  assert.equal(await colorAnillo(), acento.chatgpt)
  await p.evaluate(() => minimizeIcon())
  await p.locator('#stage.closed').waitFor()
  assert.equal(await fondoBarra(), negro)
  assert.equal(await colorAnillo(), acento.chatgpt)
})

test('los alias y favoritos son locales y el filtro de proyectos deja pasar los permisos', async t => {
  const { pagina: p, ve } = await abrir(t, VIEJA)
  const llega = contar(p)
  await llega('uno', { app: 'claude', project: 'Casa', name: 'Portada', ...TRABAJA })
  await llega('dos', { app: 'claude', project: 'Herramientas', name: 'Pruebas', ...TRABAJA })
  await p.locator('#face').hover()
  await p.locator('#claude').click()
  await ve('.tab', 'Portada')
  await p.locator('.tab .look').filter({ hasText: 'Portada' }).click({ button: 'right' })
  await ve('#heading', 'Título y favoritos')
  await p.locator('.alias').fill('Diseño')
  await p.getByText('☆ Fijar en Steerbar').click()
  await p.getByText('Guardar', { exact: true }).click()
  await ve('.tab', 'Diseño')
  assert.equal(await p.evaluate(() => sessions.get('uno').name), 'Portada')
  await p.locator('#claude').click({ button: 'right' })
  await p.getByText('Solo fijadas', { exact: true }).click()
  await ve('.tab.on', 'Diseño')
  await p.waitForFunction(() => document.querySelectorAll('.tab').length === 1)
  await p.locator('#claude').click({ button: 'right' })
  await p.getByText('Herramientas', { exact: true }).click()
  await ve('.tab.on','Pruebas')
  await p.evaluate(() => receive({type:'request',request:{id:'pedir',kind:'permission',session:'uno',tool:'Bash',input:{command:'echo prueba'}}}))
  await p.locator('#face[data-mood=permission]').waitFor()
  await ve('#msg','echo prueba')
  await p.evaluate(() => receive({type:'closed',request:'pedir',session:'uno',by:'app'}))
  await p.locator('#face:not([data-mood=permission])').waitFor()
  await p.locator('#claude').click({ button: 'right' })
  await p.getByText('Todas', { exact: true }).click()
  await ve('.tab', 'Diseño')
  await p.locator('.tab .look').filter({ hasText: 'Diseño' }).click({ button: 'right' })
  await p.getByText('Restaurar original').click()
  await ve('.tab', 'Portada')
})

test('reposo configurable, reactivación, tamaño y detección de proveedores', async t => {
  const { pagina: p, ve } = await abrir(t, VIEJA)
  await ve('.tab.on', 'Un faro')
  await p.locator('#face').click({button:'right'})
  await ve('#heading','Opciones')
  await p.getByText('Compacto', {exact:true}).click()
  await p.locator('#stage.compact').waitFor()
  assert.equal(await p.locator('#core').evaluate(e => e.offsetWidth),294)
  await p.getByText('Amplio',{exact:true}).click()
  await p.locator('#stage.wide-card').waitFor()
  assert.equal(await p.locator('#core').evaluate(e=>e.offsetWidth),400)
  await p.getByText('1 min',{exact:true}).click()
  await p.locator('#close').click()
  await p.mouse.move(1,1)
  await p.locator('#stage:not(.open)').waitFor()
  await p.evaluate(() => { devices=[false,true]; plugin='missing'; syncApps(); lastActivity=Date.now()-62000; updateRest() })
  await p.locator('#quick').waitFor({timeout:2600})
  assert.equal(await p.locator('#claude').isVisible(), false)
  await p.locator('#quick').click()
  await ve('#msg','Conversación nueva')
  await p.locator('#input').fill('mi texto')
  await p.evaluate(()=>{lastActivity=0;updateRest()})
  assert.equal(await p.evaluate(()=>resting),false)
  await p.locator('#input').fill('')
  await p.locator('#input').blur()
  await p.mouse.move(1,1)
  await p.evaluate(()=>{go(1,'');opened=false;lastActivity=0;updateRest()})
  await p.locator('#quick').waitFor({timeout:2600})
  await contar(p)('marcha', {app:'chatgpt', name:'Mi proyecto', ...TRABAJA})
  await p.locator('#quick').waitFor({state:'hidden',timeout:2200})
  await ve('.tab.on','Mi proyecto')
  assert.deepEqual(await p.evaluate(()=>{
    const before = [...sessions.values()]
    sessions.clear()
    plugin='missing';gpt.hooks='none';devices=[false,false]
    for(const st of state) {st.pinned='';st.draft=''}
    syncApps()
    const result = connected()
    for (const s of before) sessions.set(s.id,s)
    return result
  }),[])
})

test('la cara prioriza solicitudes y luego presenta los resultados pendientes sin cambiar el borrador', async t => {
  const { pagina: p, ve } = await abrir(t, VIEJA)
  const llega = contar(p)
  const cara = mood => p.locator('#face[data-mood="' + mood + '"]').waitFor({ timeout: 2500 })
  const fin = texto => ({ status: 'idle', turn: { id: 'turno', at: 1, end: Date.now(), reason: 'answer' }, final: { text: texto } })
  await p.locator('#core').hover()
  await p.locator('#input').fill('Mi borrador')
  await llega('una', { app: 'claude', name: 'Código', ...TRABAJA, pace: { phase: 'think', steps: [], tokens: 0, spent: {}, at: Date.now() } })
  await cara('thinking')
  await llega('dos', { app: 'claude', name: 'Pruebas', ...TRABAJA })
  await p.evaluate(() => receive({ type: 'request', request: { id: 'preg', kind: 'question', session: 'dos', input: { questions: [{ question: '¿Qué prefieres?', options: [] }] } } }))
  await cara('question')
  await p.evaluate(() => receive({ type: 'request', request: { id: 'perm', kind: 'permission', session: 'una', tool: 'Bash', input: { command: 'echo prueba' } } }))
  await cara('permission')
  await llega('una', fin('Primer resultado.'))
  await llega('dos', fin('Segundo resultado.'))
  await p.evaluate(() => receive({ type: 'closed', request: 'perm', session: 'una', by: 'app' }))
  await cara('question')
  await p.evaluate(() => receive({ type: 'closed', request: 'preg', session: 'dos', by: 'app' }))
  await cara('done')
  assert.equal(await p.locator('#input').inputValue(), 'Mi borrador')
  assert.equal(await p.locator('#detail').isVisible(), false)
  await p.locator('#input').fill('')
  await p.locator('#input').blur()
  await ve('#detail', 'Primer resultado.')
  assert.equal(await p.locator('#said').isVisible(), false)
  await p.locator('#detail').getByText('Responder', { exact: true }).click()
  await p.locator('#input:focus').waitFor({ timeout: 2500 })
  await ve('.tab.on', 'Código')
  await p.locator('#detail').waitFor({ state: 'hidden', timeout: 2000 })
  await p.locator('#input').blur()
  await ve('#detail', 'Segundo resultado.')
  await p.locator('#close').click()
  await llega('dos', fin('Segundo resultado.'))
  await p.locator('#detail').waitFor({ state: 'hidden', timeout: 2000 })
  assert.equal(await p.locator('#input').evaluate(e => document.activeElement === e), false)
})

test('cada conversación abierta tiene su pestaña, y al pulsarla se ve', async t => {
  const { pagina, ventana, ve, hasta } = await abrir(t, VIEJA)
  const llega = contar(pagina), pestana = nombre => pagina.locator('.tab', { hasText: nombre }), ancho = async nombre => (await pestana(nombre).boundingBox()).width
  await ve('#project', 'Un faro')
  await ve('.tab.on', 'Un faro')
  assert.equal(await pagina.locator('.tab').count(), 1)
  assert.equal(await pestana('Un faro').locator('use').first().getAttribute('href'), '#i-bolt', 'el chat normal lleva su rayo')

  // Sin haber elegido ninguna, la tarjeta va a la que trabaja
  await llega('menu', { app: 'chatgpt', name: 'Menú roto', ...TRABAJA })
  await ve('.tab.on', 'Menú roto')
  await pagina.waitForTimeout(400)
  assert.ok(await ancho('Un faro') <= 105 && await ancho('Menú roto') > 80)

  // Al elegir una se queda en ella, y lo que estabas escribiendo, en la suya
  await pagina.locator('#core').hover()
  await pagina.locator('#input').fill('a medias')
  await pestana('Un faro').locator('.look').click()
  await ve('#project', 'Un faro')
  assert.equal(await pagina.locator('#input').inputValue(), '')
  await pestana('Menú roto').locator('.mark.busy').waitFor()
  await pestana('Menú roto').locator('.look').click()
  assert.equal(await pagina.locator('#input').inputValue(), 'a medias')
  await pagina.locator('#input').fill('')
  await pestana('Un faro').locator('.look').click()

  // Si otra te necesita, la tarjeta va a ella. Si te vuelves, la dejas para luego
  await pagina.evaluate(() => receive({ type: 'request', request: { id: 'p1', session: 'menu', kind: 'permission', tool: 'Bash', input: { command: 'npm run build' }, rules: [], agent: '' } }))
  await ve('.tab.on', 'Menú roto')
  await ve('#msg', 'npm run build')
  await pestana('Un faro').locator('.look').click()
  await ve('#project', 'Un faro')
  await pagina.locator('#msg').waitFor({ state: 'hidden' })
  await pestana('Menú roto').locator('.mark.wait').waitFor()
  await pagina.locator('#claude').click()
  await pagina.locator('#chatgpt .mark.wait').waitFor()
  await pagina.locator('#chatgpt').click()
  await ve('#msg', 'npm run build')      // al volver a la aplicación, lo primero es lo que te espera
  await pagina.evaluate(() => receive({ type: 'closed', request: 'p1', session: 'menu', by: 'app' }))
  await ve('#project', 'Un faro')

  // La que acaba mientras miras otra lo dice hasta que la ves
  await llega('menu', { status: 'idle', turn: { id: 'turno', at: 1, end: Date.now(), reason: 'answer' }, final: { text: 'Ya abre.' } })
  await pestana('Menú roto').locator('.mark.done').waitFor()
  await pestana('Menú roto').locator('.look').click()
  await hasta('Terminado')
  await pestana('Un faro').locator('.look').click()
  await pagina.waitForTimeout(200)
  assert.equal(await pestana('Menú roto').locator('.mark').count(), 0)

  // La que se cierra se va, menos si es la que estás viendo
  await llega('menu', {}, false)
  await pestana('Menú roto').waitFor({ state: 'detached' })
  await llega('menu', {})
  await pestana('Menú roto').locator('.look').click()
  await llega('menu', {}, false)
  await pagina.locator('.tab.on.away', { hasText: 'Menú roto' }).waitFor()
  await pagina.locator('#core').hover()
  await pestana('Menú roto').locator('.shut').click()
  await ve('.tab.on', 'Un faro')
  await pagina.evaluate(() => receive({ type: 'gone', session: 'menu' }))      // lo que contestaría el núcleo

  // La de la ventana sigue a la ventana, tenga la conversación que tenga
  ventana.poner({ titulo: 'Recetas', mensajes: [[true, 'pan'], [false, 'Harina, agua y sal.']] })
  await ve('.tab.on', 'Recetas')
  assert.equal(await pagina.locator('.tab').count(), 1)
  ventana.poner({ cerrada: true })
  await ve('#msg', 'Abre la ventana de ChatGPT')
  assert.equal(await pagina.locator('.tab').count(), 0)
})

test('con muchas conversaciones, las que no caben se eligen en la lista', async t => {
  const { pagina, ve } = await abrir(t, { cerrada: true }), llega = contar(pagina)
  for (let i = 1; i <= 7; i++) await llega('c' + i, { app: 'chatgpt', name: 'Conversación ' + i, status: 'idle', turn: { id: 't' + i, at: i, end: i + 1, reason: 'answer' } })
  await pagina.locator('#others').waitFor()
  assert.equal(await pagina.locator('.tab').count(), 4)
  await pagina.waitForTimeout(400)
  const [tira, tarjeta] = await pagina.evaluate(() => [tabs, core].map(e => e.getBoundingClientRect().right))
  assert.ok(tira < tarjeta, 'no se sale de la tarjeta')
  // La que se pone a trabajar sin que se la vea asoma
  const escondida = await pagina.evaluate(() => [...sessions.values()].find(s => !strip.has('1' + s.id)).id)
  await pagina.locator('.tab:not(.on) .look').first().click()
  await llega(escondida, TRABAJA)
  await pagina.locator('.tab:not(.on) .mark.busy').waitFor()
  assert.equal(await pagina.locator('.tab').count(), 4)
  await pagina.locator('#others').click()
  await pagina.locator('#detail .entry', { hasText: 'Conversación 1' }).click()
  await ve('.tab.on', 'Conversación 1')
})

test('la que ya se sigue con el plugin no sale otra vez por su ventana', async t => {
  const { b, hud, ventana } = await abrir(t, { cerrada: true }, undefined, 'Claude')
  const { port, token } = JSON.parse(fs.readFileSync(path.join(b.datos, 'conexion.json'), 'utf8'))
  const contarla = () => fetch(`http://127.0.0.1:${port}/plugin/state`, { method: 'POST', headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json' }, body: JSON.stringify({ session: 'del-plugin', set: { app: 'claude', name: 'Construir Steerbar', status: 'idle' } }) })
  await contarla()
  const seguir = setInterval(contarla, 2000)
  t.after(() => clearInterval(seguir))
  await hud.hasta(() => hud.sesiones.has('del-plugin'), 'la del plugin')
  ventana.poner({ cerrada: false, ventana: 'Construir Steerbar', mensajes: [[true, 'hola'], [false, 'Hola']] })
  await new Promise(r => setTimeout(r, 7000))
  assert.deepEqual([...hud.sesiones.keys()], ['del-plugin'])
})

test('el uso es el último que se sabe, y el de un plazo terminado no sale', async t => {
  const { pagina } = await abrir(t, { cerrada: true }, undefined, 'Claude')
  const sale = (limits, limitsAt) => pagina.evaluate(async set => {
    receive({ type: 'usage', app: 'claude', set })
    await new Promise(r => setTimeout(r, 100))
    const e = document.querySelector('#spent')
    return e.hidden ? '' : e.ariaLabel.split(' %')[0]
  }, { limits, limitsAt })
  const ahora = Date.now(), cinco = (percentUsed, resetsAt) => [{ kind: 'five_hour', percentUsed, resetsAt }]
  assert.equal(await sale(cinco(40, ahora + 6e5), ahora), '40')
  assert.equal(await sale(cinco(41, ahora - 1000), ahora), '')
  assert.equal(await sale(cinco(42), ahora), '42')
  assert.equal(await sale(cinco(43), ahora - 7e5), '')
  // Una sesión que lleva horas quieta repite el de entonces
  await pagina.evaluate(ahora => receive({ type: 'session', session: 's1', online: true, set: { app: 'claude', status: 'idle', limits: [{ kind: 'five_hour', percentUsed: 9, resetsAt: ahora + 6e5 }], limitsAt: ahora - 5e6 } }), ahora)
  assert.equal(await sale(cinco(44), ahora), '44')
  // El de la semana solo sale cuando es el que aprieta
  const semana = percentUsed => [{ kind: 'seven_day', percentUsed }]
  assert.equal(await sale([...cinco(45), ...semana(50)], ahora), '45')
  assert.equal(await sale([...cinco(45), ...semana(88)], ahora), '88')
  // Si trabaja otra en la nube, lo que midió la que está quieta se ha quedado corto
  assert.equal(await sale([], ahora), '9')
  await pagina.evaluate(ahora => receive({ type: 'session', session: 'ventana-1', online: true, set: { app: 'claude', status: 'busy', turn: { id: 't', at: ahora, end: 0 } } }), ahora)
  assert.equal(await sale([], ahora), '')
})

test('desde aquí se empieza un chat nuevo en ChatGPT y una sesión nueva en Claude', async t => {
  for (const [app, alPrincipio, cual, boton, enviar, vacia, empezada] of [
    ['ChatGPT', VIEJA, 'Chat nuevo de ChatGPT', 'Nuevo chat fuera de un proyecto', 'Enviar', { titulo: 'ChatGPT', mensajes: [] }, { titulo: 'Un pozo', trabaja: true, mensajes: [[true, 'cuéntame otro']] }],
    ['Claude', { mensajes: [[false, 'Hola']] }, 'Sesión nueva de Claude', 'New', 'Send', { nueva: true }, { nueva: false, titulo: 'Un pozo', trabaja: 'Percolating…', mensajes: [[true, 'cuéntame otro']] }],
  ]) await t.test(app, async t => {
    const { pagina, ventana, ve, hasta, escribir } = await abrir(t, alPrincipio, undefined, app)
    await ve('#project', app === 'Claude' ? 'Construir Steerbar' : 'Un faro')
    await pagina.locator('#add').click()
    await pagina.locator('#detail .entry', { hasText: cual }).click()
    await ve('#msg', 'Conversación nueva')
    if (process.env.FOTOS) { await pagina.waitForTimeout(500); await pagina.screenshot({ path: path.join(process.env.FOTOS, `nueva-${app}.png`) }) }
    await escribir('cuéntame otro')
    assert.equal(await ventana.hasta('pulsa'), boton)
    assert.equal(ventana.hechos().length, 1, 'no escribe hasta que se abre')
    ventana.olvidar()
    ventana.poner(vacia)
    assert.equal(await ventana.hasta('escribe'), 'cuéntame otro')
    ventana.poner({ borrador: 'cuéntame otro' })
    assert.equal(await ventana.hasta('pulsa'), enviar)
    ventana.poner({ borrador: '', ...empezada })
    await ve('#project', 'Un pozo')
    await hasta('Pensando')
    assert.equal(await pagina.locator('.tab').count(), 1, 'la pestaña de la nueva ya es la suya')
  })
})

test('solo cerrar una pestaña la llena de color, la vuelve blanca y envía el polvo al proveedor', async t => {
  const { pagina: p, ve } = await abrir(t, VIEJA, null, 'ChatGPT', PLUGINS)
  const llega = contar(p)
  await ve('.tab.on', 'Un faro')
  await llega('otra', { app: 'chatgpt', name: 'Otra', status: 'idle' })
  await p.locator('.tab', { hasText: 'Otra' }).waitFor()
  await p.evaluate(() => {
    window.polvo = []
    window.tintes = []
    window.observarPolvo = new MutationObserver(rs => {
      for (const r of rs) for (const n of r.addedNodes) {
        if (!(n instanceof Element)) continue
        if (n.matches('.tab-tint')) {
          const colores = []
          window.tintes.push(colores)
          const medir = () => {
            if (!n.isConnected || document.querySelector('#air canvas.tab-dust')) return
            const estilo = getComputedStyle(n)
            if (estilo.maskImage === 'none' && estilo.opacity === '1' && colores.at(-1) !== estilo.backgroundColor)
              colores.push(estilo.backgroundColor)
            requestAnimationFrame(medir)
          }
          medir()
        }
        const polvo = n.matches('canvas.tab-dust') ? n : n.querySelector('canvas.tab-dust')
        if (polvo) window.polvo.push({
          destino: polvo.dataset.target,
          enAire: !!polvo.closest('#air'),
          puntero: getComputedStyle(polvo).pointerEvents,
        })
      }
    })
    window.observarPolvo.observe(document.querySelector('#air'), { childList: true, subtree: true })
  })
  await p.locator('.tab', { hasText: 'Otra' }).locator('.look').hover()
  await ve('.tab.on', 'Un faro')
  await p.locator('.tab', { hasText: 'Otra' }).locator('.look').click()
  await ve('.tab.on', 'Otra')
  await p.locator('#claude').click()
  await p.locator('#chatgpt').click()
  await ve('.tab.on', 'Otra')
  assert.deepEqual(await p.evaluate(() => window.polvo), [], 'navegar no crea polvo')
  assert.deepEqual(await p.evaluate(() => window.tintes), [], 'navegar no tiñe las pestañas')

  const comprobarTinte = async (n, acento) => {
    const colores = await p.evaluate(i => window.tintes[i], n)
    assert.equal(colores[0], acento, 'se ve toda la pestaña con el acento del proveedor')
    assert.equal(colores.at(-1), 'rgb(255, 255, 255)', 'se ve toda la pestaña blanca antes del polvo')
  }

  await p.locator('.tab.on').hover()
  await p.locator('.tab.on .shut').click()
  await p.waitForFunction(() => window.polvo.length > 0)
  assert.deepEqual(await p.evaluate(() => window.polvo), [
    { destino: 'chatgpt', enAire: true, puntero: 'none' },
  ])
  await comprobarTinte(0, 'rgb(130, 183, 255)')
  assert.equal(await p.locator('#air canvas.tab-dust').count(), 1)
  assert.equal(await p.locator('.dust-particle').count(), 0)
  await p.locator('#air canvas.tab-dust').waitFor({ state: 'detached', timeout: 1800 })
  await ve('.tab.on', 'Un faro')

  await p.locator('.tab.on .look').click({ button: 'middle' })
  await p.waitForFunction(() => window.polvo.length === 2)
  assert.deepEqual(await p.evaluate(() => window.polvo.map(x => x.destino)), ['chatgpt', 'chatgpt'])
  await comprobarTinte(1, 'rgb(130, 183, 255)')
  assert.equal(await p.locator('.dust-particle').count(), 0)
  await p.locator('#air canvas.tab-dust').waitFor({ state: 'detached', timeout: 1800 })

  let cierres = 2
  for (const [id, boton, acento] of [['claude', 'claude', 'rgb(255, 173, 131)'], ['hermes', 'app-hermes', 'rgb(192, 152, 255)']]) {
    const nombre = 'Cerrar en ' + id
    await llega('polvo-' + id, { app: id, name: nombre, status: 'idle' })
    await p.locator('#face').hover()
    await p.locator('#' + boton).click()
    await ve('.tab.on', nombre)
    await p.locator('.tab.on .look').click({ button: 'middle' })
    await p.waitForFunction(n => window.polvo.length === n, ++cierres)
    assert.equal(await p.evaluate(() => window.polvo.at(-1).destino), boton)
    await comprobarTinte(cierres - 1, acento)
    await p.locator('#air canvas.tab-dust').waitFor({ state: 'detached', timeout: 1800 })
  }
})

test('cerrar con movimiento reducido no crea polvo', async t => {
  const { pagina: p, ve } = await abrir(t, VIEJA)
  await p.emulateMedia({ reducedMotion: 'reduce' })
  await p.locator('html.calm').waitFor()
  await ve('.tab.on', 'Un faro')
  await p.evaluate(() => {
    window.polvo = 0
    new MutationObserver(rs => {
      for (const r of rs) for (const n of r.addedNodes)
        if (n instanceof Element && (n.matches('.tab-tint, .tab-dust, .dust-particle') || n.querySelector('.tab-tint, .tab-dust, .dust-particle'))) window.polvo++
    }).observe(document.querySelector('#air'), { childList: true, subtree: true })
  })
  await p.locator('.tab.on').hover()
  await p.locator('.tab.on .shut').click()
  await p.locator('.tab').waitFor({ state: 'detached' })
  assert.equal(await p.evaluate(() => window.polvo), 0)
  await contar(p)('otra', { app: 'chatgpt', name: 'Otra', status: 'idle' })
  await ve('.tab.on', 'Otra')
  await p.locator('.tab.on .look').click({ button: 'middle' })
  await p.locator('.tab').waitFor({ state: 'detached' })
  assert.equal(await p.evaluate(() => window.polvo), 0)
})

test('el color florece al cambiar de estado y no al repetirlo', async t => {
  const { pagina: p, ve } = await abrir(t, VIEJA)
  const llega = contar(p)
  await ve('.tab.on', 'Un faro')
  await p.evaluate(() => {
    window.flores = []
    new MutationObserver(rs => {
      for (const r of rs) for (const n of r.addedNodes) {
        if (!(n instanceof Element)) continue
        const flor = n.matches('.state-bloom') ? n : n.querySelector('.state-bloom')
        if (flor) window.flores.push(flor.dataset.tone)
      }
    }).observe(document.querySelector('#core'), { childList: true, subtree: true })
  })
  await llega('estado', { app: 'chatgpt', name: 'Estado', status: 'idle' })
  await p.locator('.tab', { hasText: 'Estado' }).locator('.look').click()
  await ve('.tab.on', 'Estado')
  assert.equal(await p.locator('#core .state-bloom').count(), 0, 'abrir no produce un cambio de estado')
  assert.deepEqual(await p.evaluate(() => window.flores), [])
  await llega('estado', TRABAJA)
  const onda = p.locator('#core .state-bloom[data-tone="go"]')
  await onda.waitFor({ state: 'attached' })
  const color = await onda.evaluate(capa => {
    const cinta = capa.firstElementChild, animacion = cinta.getAnimations()[0]
    const duracion = animacion.effect.getTiming().duration, tiempo = animacion.currentTime
    animacion.pause()
    const altos = [.18, .52, .82].map(fase => {
      animacion.currentTime = fase * duracion
      return cinta.getBoundingClientRect().top
    })
    animacion.currentTime = tiempo
    animacion.play()
    return {
      altos,
      fondos: getComputedStyle(cinta).backgroundImage.match(/radial-gradient/g)?.length,
      sobrePapel: capa.previousElementSibling.matches('.paper'),
      puntero: getComputedStyle(capa).pointerEvents,
    }
  })
  assert.ok(color.altos[0] > color.altos[1] && color.altos[1] > color.altos[2], 'la onda asciende por las filas')
  assert.ok(color.fondos >= 4, 'la onda conserva varios focos de color')
  assert.equal(color.sobrePapel, true)
  assert.equal(color.puntero, 'none')
  await llega('estado', TRABAJA)
  await p.locator('#core .state-bloom').waitFor({ state: 'detached', timeout: 1800 })
  await llega('estado', TRABAJA)
  assert.deepEqual(await p.evaluate(() => window.flores), ['go'])
  await llega('estado', { status: 'waiting' })
  await p.locator('#core .state-bloom[data-tone="wait"]').waitFor({ state: 'attached' })
  await llega('estado', { status: 'waiting' })
  await p.locator('#core .state-bloom').waitFor({ state: 'detached', timeout: 1800 })
  await llega('estado', { status: 'waiting' })
  assert.deepEqual(await p.evaluate(() => window.flores), ['go', 'wait'])
})

test('la barra se despliega y conserva sus controles sin elegir chats al pasar el ratón', async t => {
  const { pagina: p, ve } = await abrir(t, VIEJA)
  await ve('.tab.on', 'Un faro')
  await contar(p)('otra', { app: 'chatgpt', name: 'Otra', status: 'idle' })
  await p.locator('.tab', { hasText: 'Otra' }).waitFor()
  await p.mouse.move(2, 2)
  await p.locator('#stage:not(.open):not(.closed)').waitFor({ timeout: 3000 })
  await p.evaluate(() => {
    window.pliegues = []
    window.medirPliegue = true
    const medir = () => {
      for (const a of document.querySelector('#rail').getAnimations({ subtree: true }))
        if (a.id.startsWith('fold-')) window.pliegues.push(a.id)
      if (window.medirPliegue) requestAnimationFrame(medir)
    }
    requestAnimationFrame(medir)
  })
  await p.locator('#face').hover()
  await p.locator('#stage.open').waitFor({ timeout: 3000 })
  await p.waitForFunction(() => window.pliegues.length > 0, null, { timeout: 2500 })
  await p.waitForFunction(() => !document.querySelector('#rail').getAnimations({ subtree: true }).some(a => a.id.startsWith('fold-')), null, { timeout: 2500 })
  await p.evaluate(() => { window.medirPliegue = false })
  for (const id of ['face', 'claude', 'chatgpt', 'usage', 'add', 'hide', 'input'])
    assert.equal(await p.locator('#' + id).isVisible(), true, id + ' sigue a la vista')
  await p.locator('.tab', { hasText: 'Otra' }).locator('.look').hover()
  await p.locator('#claude').hover()
  await ve('.tab.on', 'Un faro')
  await ve('#project', 'Un faro')
  assert.equal(await p.locator('#chatgpt').getAttribute('aria-pressed'), 'true')

  await p.emulateMedia({ reducedMotion: 'reduce' })
  await p.locator('html.calm').waitFor()
  await p.mouse.move(2, 2)
  await p.locator('#stage:not(.open):not(.closed)').waitFor({ timeout: 3000 })
  await p.evaluate(() => { window.pliegues = []; window.medirPliegue = true })
  // Observa también los primeros fotogramas de la apertura reducida.
  await p.evaluate(() => {
    const medir = () => {
      for (const a of document.querySelector('#rail').getAnimations({ subtree: true }))
        if (a.id.startsWith('fold-')) window.pliegues.push(a.id)
      if (window.medirPliegue) requestAnimationFrame(medir)
    }
    requestAnimationFrame(medir)
  })
  await p.locator('#face').hover()
  await p.locator('#stage.open').waitFor({ timeout: 3000 })
  await p.waitForTimeout(650)
  assert.deepEqual(await p.evaluate(() => { window.medirPliegue = false; return window.pliegues }), [])
  assert.equal(await p.locator('#chatgpt').isVisible(), true)
  assert.equal(await p.locator('#input').isVisible(), true)
})

test('un permiso enseña todo lo que se va a aprobar, también lo que no se ve', async t => {
  const { pagina: p, ve } = await abrir(t, VIEJA)
  await ve('#project', 'Un faro')
  const pide = (id, tool, input, mas = {}) => p.evaluate(([id, tool, input, mas]) => {
    for (const st of state) st.notices = []
    receive({ type: 'request', request: { id, session: [...sessions.keys()][0], kind: 'permission', tool, input, rules: [], agent: '', ...mas } })
  }, [id, tool, input, mas])
  const caja = () => p.locator('#msg .awake .cmd, #msg .cmd').last().textContent()

  await pide('u1', 'Bash', { command: 'echo hola\u202e # rm\u200b -rf', description: 'Saluda', timeout: 5000 })
  await ve('#msg .cmd', 'echo hola‹U+202E› # rm‹U+200B› -rf')
  await ve('#msg', 'Lleva caracteres que no se ven')
  assert.equal(await caja(), 'echo hola‹U+202E› # rm‹U+200B› -rf', 'lo que no cambia qué hace no estorba')

  await pide('u2', 'mcp__mis_servidores__ejecutar', { command: 'reiniciar', host: 'produccion', description: { que: 'todo' } })
  await ve('#msg .cmd', 'host: produccion')
  await ve('#msg', 'ejecutar (mis servidores)')
  assert.equal(await caja(), 'reiniciar\n\nhost: produccion\ndescription: {\n "que": "todo"\n}')
  await pide('u3', 'mcp__otro__navigate', { url: 'https://ejemplo.test/' })
  await ve('#msg', 'Es una herramienta de «otro»')

  await pide('u4', 'Write', { file_path: 'a.txt', content: 'año\r\n\tfamilia 👨‍👩‍👧 y ⚠️\nfin' })
  await ve('#msg .cmd', 'familia 👨‍👩‍👧 y ⚠️')
  assert.equal(await p.locator('#msg', { hasText: '‹U+' }).count(), 0, 'lo normal se queda como está')

  await pide('u5', 'ExitPlanMode', { plan: '1. Compilar', allowedPrompts: [{ tool: 'Bash', prompt: 'borrar la carpeta' }] }, { kind: 'plan' })
  await ve('#msg', 'después podrá sin preguntar: borrar la carpeta')
})
