// Genera una prueba local y portátil con los mismos componentes del ejecutable.
// node diseno/movimiento.mjs <destino.html>
import fs from 'node:fs'
const read = file => fs.readFileSync(new URL('../interfaz/' + file,import.meta.url),'utf8')
if (!process.argv[2]) throw Error('Indica el archivo HTML de destino.')

function scenes(){
  api = async () => ({ok:true})
  const now=Date.now()-84000
  const mock=(id,name,a)=>({id,online:true,text:{turn:'a',from:0,at:0,add:''},set:{
    name,app:a,project:'Steerbar',turn:{id:'a',at:now,end:0},status:'busy',
    tasks:['Definir la paleta','Afinar el movimiento','Probar la interfaz'].map((subject,i)=>({
      id:id+i,subject,status:['completed','in_progress','pending'][i]
    })),context:{percent:42},limits:[{kind:'five_hour',percentUsed:28,resetsAt:new Date(Date.now()+7200000).toISOString()}],
  }})
  const sessionsPreview=[mock('color','Paleta de color','chatgpt'),mock('motion','Movimiento','chatgpt'),mock('portada','La portada','claude')]
  const update=(s,set)=>receive({type:'session',session:s.id,online:true,set})
  let ticket=0
  function reset(){
    ticket++
    showPin(false)
    trip++
    for (const a of docking) a.cancel()
    travel = null
    stage.classList.remove('travelling','arriba','izquierda')
    document.documentElement.classList.remove('shell')
    for (const prop of ['top','bottom','left','transform','--pin']) stage.style.removeProperty(prop)
    Object.assign(spot,{up:false,edge:44})
    Flow.cancel()
    input.blur()
    input.value=''
    app=1
    panel=''
    hiddenTabs.clear()
    clearTimeout(resultTimer)
    result=null
    state.forEach((_,i)=>state[i]=newState())
    drafts.clear()
    stage.hidden=false
    kept=opened=true
    receive({ type:'hello',shell:false,localAgents:false,plugin:'ok',chatgpt:{hooks:'ask',plan:false},requests:[],
      voice:{state:'missing',size:0},sessions:sessionsPreview })
    preferences.idle=0
    go(1,'motion')
    refresh()
  }
  const pause = ms => new Promise(resolve=>setTimeout(resolve,ms))
  // El marco representa el escritorio. Solo simulamos el desplazamiento
  // horizontal que en la aplicación ejecuta Windows.
  async function slide(n, right) {
    const start = stage.getBoundingClientRect()
    document.documentElement.classList.add('shell')
    stage.style.left = start.left + 'px'
    if (!spot.up) stage.style.top = start.top + 'px'
    opened = true
    refresh()
    beginTravel()
    const inset = (innerWidth - preferences.width) / 2
    const end = right ? innerWidth - preferences.width - DOCK : DOCK
    const startTime = performance.now()
    for (;;) {
      const now = await new Promise(resolve=>requestAnimationFrame(resolve))
      if (ticket !== n) return false
      const t = reduced.matches ? 1 : clamp((now-startTime)/720, 0, 1)
      const ease = t*t*(3-2*t)
      stage.style.left = (start.left+(end-start.left)*ease)+'px'
      moveTravel(travel.start+((right ? travel.bottom : DOCK)-travel.start)*ease)
      if (t===1) break
    }
    finishTravel({left:inset-end,right:innerWidth+inset-end})
    clearTimeout(leaving)
    toward = null
    return true
  }
  async function demo(which){
    reset()
    const n=ticket
    const next=async ms=>{await pause(ms);return ticket===n}
    if (!await next(350)) return
    if(which==='dust'||which==='all'){
      shut('motion')
      if (!await next(1480)) return
    }
    if(which==='color'||which==='all'){
      const s=shown(app)
      for (const [status,phase] of [['busy','think'],['waiting',''],['busy','tool'],['idle','']]){
        if (status==='idle') {
          // La isla de respuesta no debe tapar la transición que se está estudiando.
          s.told='a'
          s.tasks=s.tasks.map(item=>({...item,status:'completed'}))
        }
        update(s,{status,pace:{phase,steps:[],tokens:0,spent:{},at:Date.now()},turn:{id:'a',at:now,end:status==='idle'?Date.now():0,reason:'answer'}})
        if (!await next(1370)) return
      }
    }
    if(which==='fold'||which==='all'){
      leaveResult()
      opened=false
      refresh()
      if (!await next(800)) return
      opened=true
      refresh()
      if (!await next(760)) return
      visit(0)
      if (!await next(820)) return
      visit(1)
      if (!await next(650)) return
    }
    if(which==='move'||which==='all'){
      leaveResult()
      if (!await slide(n,true) || !await next(930)) return
      if (!await slide(n,false) || !await next(850)) return
    }
    parent.postMessage('ready','*')
  }
  // La simulación se limita a este marco. Ninguna acción contacta con un proveedor.
  addEventListener('message',e=>{
    if(e.source!==parent)return
    if(e.data==='reset'){reset();return}
    if(['dust','color','fold','move','all'].includes(e.data))demo(e.data)
  })
  reset()
}

const source=read('index.html')
  .replace('<title>Steerbar</title>','<title>Vista de Steerbar</title><meta http-equiv="Content-Security-Policy" content="default-src \'none\'; style-src \'unsafe-inline\'; script-src \'unsafe-inline\'; img-src data: blob:; connect-src \'none\'">')
  .replace(/<link rel="stylesheet" href="([^"]+)">/g,(_,css)=>'<style>'+read(css)+'</style>')
  .replace(/<script src="([^"]+)"><\/script>/g,(_,js)=>{
    if(js==='demo.js')return '<script>('+scenes.toString()+')()</script>'
    const file=read(js).replace(/^const key = location.hash.*$/m,"const key = ''")
    return '<script>'+file.replace(/<\/script/gi,'<\\/script')+'</script>'
  })
  .replace('</head>',`<style>html,body{overflow:hidden}.stage{margin:62px auto 0;left:-23px;max-height:calc(100vh - 70px)}.stage.closed{left:0}</style></head>`)
const escaped=source.replaceAll('&','&amp;').replaceAll('"','&quot;')
const page = `<!doctype html><html lang="es"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Steerbar · Movimiento</title>
<style>
*{box-sizing:border-box}body{margin:0;color:#fff0e6;background:#1d1c1d;font:15px/1.45 "Segoe UI",system-ui,sans-serif}
main{width:min(1120px,93%);margin:0 auto 30px}
header,footer,.head,.row{display:flex;align-items:center;justify-content:space-between;gap:14px}
header{height:92px}header b{font-size:30px;letter-spacing:-1.6px;display:flex;align-items:center;gap:9px}
small,.stamp{font:12px Consolas,monospace;text-transform:uppercase;letter-spacing:1.5px;color:#dabfaf}
h1{font-size:clamp(35px,3.8vw,48px);font-weight:620;letter-spacing:-2px;line-height:1.05;margin:12px 0 16px}
p{margin:0;color:#c4b8b2}.grid{display:grid;grid-template-columns:1fr 380px;gap:16px}
.board{position:relative;display:grid;place-items:center;overflow:hidden;border-radius:26px;min-height:555px;background:radial-gradient(ellipse at 30% 20%,#7458545c,transparent 58%),radial-gradient(ellipse at 89% 78%,#4335579c,transparent 56%),#2b2528}
.board:before{content:'';position:absolute;inset:0;background:radial-gradient(#ffe5d316 .82px,transparent 1px) 0 0/19px 19px;pointer-events:none}
.stamp{position:absolute;left:25px;top:24px;display:flex;align-items:center;gap:8px}.stamp:before{content:'';width:7px;height:7px;background:#b9ebaa;border-radius:50%}
iframe{width:min(626px,calc((100% - 8px)/var(--size,1)));height:462px;position:absolute;top:55px;left:50%;border:0;transform-origin:top center;transform:translateX(-50%) scale(var(--size,1))}
aside{padding:32px 26px;background:#252425;border:1px solid #ffffff0f;border-radius:26px}
button{color:inherit;cursor:pointer;background:transparent;border:0;text-align:left;font:inherit;transition:background .2s}
button:focus-visible{outline:2px solid #ffc5a4;outline-offset:3px}
.row{width:100%;padding:12px 10px;border-radius:14px;margin:6px 0;gap:14px}
.row span:nth-child(2){flex:1}.row strong{display:block;font-size:16px;font-weight:600}.row em{display:block;font-size:13px;font-style:normal;color:#c0b7b4;margin-top:3px}
.row svg{flex:none;padding:9px;width:43px;height:43px;border-radius:13px;background:#19191b}
.row:hover,.row[aria-pressed=true]{background:#393234}
.row[aria-pressed=true] .play{color:#ffb390}
.play{color:#b4a39c;font:19px system-ui}.list{margin:24px 0}
#all{border-radius:16px;color:#241e20;background:#ffe8dc;width:100%;font-weight:600;padding:14px;text-align:center}
#all:hover{background:#ffcfb4}
#reset{border:1px solid #ffffff21;border-radius:12px;padding:8px 13px;font-size:14px}
#reset:hover{background:#ffffff0b}
footer{padding:18px 4px;flex-wrap:wrap;color:#b9afaa;font-size:13px}
@media(max-width:950px){.grid{grid-template-columns:1fr 330px}aside{padding:26px 18px}}
@media(max-width:805px){.grid{grid-template-columns:1fr}.board{min-height:0;height:calc(430px * var(--size,1) + 60px)}iframe{top:26px}.stamp{font-size:10px;top:16px;left:18px}aside{padding:22px}.row{margin:0;padding:12px 8px}header{height:74px}.list{margin:14px 0}footer{gap:8px}header small{font-size:10px}header b{font-size:24px}}
</style></head>
<body><main>
<header><b><svg width="37" height="27" viewBox="0 0 100 61" fill="currentColor"><rect x="4" y="10" width="34" height="17" rx="8.5"/><rect x="62" y="10" width="34" height="17" rx="8.5"/><rect x="46" y="34" width="34" height="17" rx="8.5"/></svg>steerbar</b><small>Estudio / 03</small></header>
<div class="grid">
<section class="board"><div class="stamp">Vista interactiva</div><iframe sandbox="allow-scripts" title="Steerbar con sesiones de ejemplo" srcdoc="${escaped}"></iframe></section>
<aside>
<div class="head"><small>Versión 0.9.23</small><button id="reset">Restablecer</button></div>
<h1>Movimiento</h1>
<p>Prueba cada gesto o usa la barra directamente. Todo ocurre en esta página.</p>
<div class="list">
<button class="row" data-scene="dust"><svg viewBox="0 0 24 24" fill="#e1c4ff"><circle cx="4" cy="5" r="2"/><circle cx="11" cy="4" r="1.5"/><circle cx="5" cy="11" r="1.2"/><circle cx="12" cy="10" r="2"/><circle cx="16" cy="15" r="1.5"/><circle cx="20" cy="20" r="2.6"/><circle cx="20" cy="11" r=".8"/><circle cx="10" cy="16" r=".9"/></svg><span><strong>Polvo iridiscente</strong><em>Acento, blanco y una estela de polvo.</em></span><span class="play">›</span></button>
<button class="row" data-scene="color"><svg viewBox="0 0 24 24"><defs><linearGradient id="wave" x2="0" y2="1"><stop stop-color="#a1ddff"/><stop offset=".55" stop-color="#e7a5ed"/><stop offset="1" stop-color="#faca8c"/></linearGradient></defs><rect x="2" y="3" width="20" height="18" rx="6" fill="url(#wave)"/></svg><span><strong>Onda de color</strong><em>El color recorre la tarjeta por dentro.</em></span><span class="play">›</span></button>
<button class="row" data-scene="fold"><svg viewBox="0 0 24 24" fill="none" stroke="#90bfff" stroke-width="1.6"><rect x="6" y="1" width="12" height="22" rx="5"/><rect x="9" y="4" width="6" height="6" rx="2" fill="#90bfff"/><path d="M10 15h4m-4 4h4"/></svg><span><strong>Despliegue</strong><em>Pliega la barra y cambia de app.</em></span><span class="play">›</span></button>
<button class="row" data-scene="move"><svg viewBox="0 0 24 24" fill="none" stroke="#adedd2" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"><path d="M3 12h18m-4-4 4 4-4 4M7 8l-4 4 4 4M12 3v18m-4-4 4 4 4-4M8 7l4-4 4 4"/></svg><span><strong>De borde a borde</strong><em>Recoge las barras y las abre hacia dentro.</em></span><span class="play">›</span></button>
</div>
<button id="all" data-scene="all">▷ &nbsp; Reproducir todo</button>
</aside></div>
<footer><span id="status" role="status">Usa la cara para minimizar o volver a abrir.</span><span>Datos de ejemplo · Sin conexión</span></footer>
</main><script>
const board=document.querySelector('.board'),frame=document.querySelector('iframe'),buttons=[...document.querySelectorAll('[data-scene]')]
const statusLine=document.getElementById('status')
new ResizeObserver(()=>board.style.setProperty('--size',Math.min(1.09,(board.clientWidth-8)/428))).observe(board)
let playing=''
function select(id){
  playing=id
  for(const button of buttons)button.setAttribute('aria-pressed',String(button.dataset.scene===id))
  document.getElementById('all').textContent=id?'■   Detener':'▷   Reproducir todo'
  statusLine.textContent=matchMedia('(prefers-reduced-motion: reduce)').matches?'Movimiento reducido activo en el sistema.':id?'Reproduciendo la demostración…':'Usa la cara para minimizar o volver a abrir.'
}
function start(id){select(id);frame.contentWindow.postMessage(id||'reset','*')}
for(const b of buttons)b.onclick=()=>start(b.id==='all'&&playing?'':b.dataset.scene)
document.getElementById('reset').onclick=()=>start('')
window.addEventListener('message',e=>{if(e.source===frame.contentWindow&&e.data==='ready')select('')})
select('')
</script></body></html>`
fs.writeFileSync(process.argv[2],page,'utf8')
