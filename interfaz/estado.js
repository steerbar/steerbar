'use strict'
/* Steerbar · interfaz
   Enseña lo que publica el núcleo y le manda tus respuestas y mensajes. Un aviso que
   espera respuesta solo se retira cuando el núcleo confirma que está resuelto.
   Cómo se ve está en tarjeta.css y cómo se mueve, en movimiento.js. */

const $ = id => document.getElementById(id)
const stage = $('stage'), core = $('core'), msg = $('msg'), detail = $('detail'), scroll = $('scroll'), input = $('input')

/* Los que tienen `rank` esperan una respuesta: no caducan, y con varios a la vez se ve el de
   rank más alto o, a igual rank, el más antiguo. Los demás agrandan la tarjeta un rato y se
   recogen solos. */
const types = {
  permission: { rank: 2, accent: '#ffd166', label: 'Necesita tu permiso' },
  question: { rank: 1, accent: '#c9a6ff', label: 'Te hace una pregunta' },
  done: { accent: '#a4ff70' },
  image: { accent: '#69bfff', ttl: 14000 },
  ack: { accent: '#ff9bb5', ttl: 4000 },
  live: { accent: '#ff9bb5' },
}
const WRONG = '#ff8f8f'       // se ha parado por un error
const CLICK_GUARD = 500      // evita responder sin querer si el aviso aparece bajo el cursor
const SETTLE = 620           // lo que se ve la respuesta antes de que el aviso se recoja
const WAIT_GRACE = 700       // lo que se espera al detalle de un permiso antes de avisar sin él
const ENTER = 80             // el ratón tiene que quedarse un poco para que salgan los botones
const LINGER = 300           // y aguantan un poco cuando se sale
const reading = text => clamp(4000 + text.length * 60, 9000, 25000)

const actions = {
  once: { label: 'Permitir', done: 'Permitido' },
  always: { label: 'Siempre', done: 'Regla guardada' },
  deny: { label: 'Denegar', done: 'Denegado' },
}

const sessions = new Map()
const sent = new Map()       // mensajes enviados que aún no se han entregado
const settled = new Set()    // preguntas de ChatGPT que ya has contestado o has quitado
const newState = () => ({ notices: [], pinned: '', auto: '', draft: '', draftFor: '', draftSession: '' })
const state = APPS.map(newState)
let app = 0, shell = false, plugin = 'ok', gpt = { hooks: 'none', plan: false }, usage = {}, pluginError = '', offline = '', panel = '', shownId = '', shownAt = -CLICK_GUARD
const talk = { on: false, ending: false }   // el dictado, que lleva voz.js
let opened = false           // el ratón está encima, o se acaba de ir
let kept = false            // la ventana se queda abierta tras elegir un proveedor
const hiddenFinals = new Set()   // turnos cuya respuesta final has quitado con «Ocultar»
const unseen = new Set()         // conversaciones que han acabado mientras mirabas otra
let front = ''               // la aplicación que tienes delante, si es Claude o ChatGPT: tampoco hace falta llamarte. Lo dice la app con el evento «front»
let glow = null              // el borde que se queda al terminar, hasta que pases el ratón
let landing = null           // de dónde sale la fila de lo que acabas de permitir
