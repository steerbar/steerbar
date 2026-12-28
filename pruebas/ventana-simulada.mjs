/* Las ventanas de ChatGPT y de Claude, tal como las vería un lector de pantalla. El núcleo las lee
   de un archivo y apunta en otro lo que les hace; los tipos y las clases son los de verdad. */
import fs from 'node:fs'

const [BOTON, CUADRO, PUNTO, LISTA, TEXTO, BARRA, GRUPO, DOCUMENTO, VENTANA] = [50000, 50004, 50007, 50008, 50020, 50021, 50026, 50030, 50032]
const caja = (kind, aria, clase, name = '', children = [], mas = {}) => ({ kind, aria, class: clase, name, children, ...mas })

export function simularVentana(archivo) {
  const estado = { titulo: 'ChatGPT', modo: 'ChatGPT', modelo: 'Instant', trabaja: false, borrador: '', mensajes: [], oculta: false, cerrada: false }
  const arbol = () => {
    let alto = 0
    // Cada párrafo ocupa un renglón y deja un hueco debajo
    const parrafos = texto => texto.split('\n\n').map(p => { alto += 60; return caja(TEXTO, 'description', '', p, [], { area: [0, alto, 600, alto + 20] }) })
    const charla = estado.mensajes.flatMap(([mio, texto]) => [
      caja(TEXTO, 'heading', 'sr-only m-0 select-none focus-visible:not-sr-only', mio ? 'Tú dijiste:' : 'ChatGPT dijo:'),
      ...parrafos(texto),
      caja(BOTON, 'button', 'no-drag', mio ? 'Copiar mensaje' : 'Leer en voz alta'),
    ])
    const principal = estado.trabaja ? 'Detener' : estado.borrador ? 'Enviar' : 'Iniciar Voz'
    const pie = caja(GRUPO, 'group', 'contents', '', [
      caja(CUADRO, 'textbox', 'ProseMirror', 'Pregunta a ChatGPT', [], { value: estado.borrador + '\n' }),
      caja(BOTON, 'button', 'no-drag', 'Seleccionar modelo de ChatGPT', [caja(TEXTO, 'description', '', estado.modelo)]),
      caja(BOTON, 'button', 'cursor-interaction size-token-button-composer flex', principal),
    ])
    const region = caja(GRUPO, 'region', 'scrollContainer-x thread-scroll-container peer/transcript', 'Conversación', [...charla, caja(TEXTO, 'heading', 'sr-only m-0 select-none', 'Escribe un mensaje'), pie])
    const barra = caja(GRUPO, 'navigation', 'sidebar', 'Navegación', [caja(BOTON, 'button', '', 'Selector de modo, modo actual: ' + estado.modo), caja(BOTON, 'button', '', 'Nuevo chat fuera de un proyecto')])
    return caja(VENTANA, '', 'Chrome_WidgetWin_1', 'ChatGPT', [caja(DOCUMENTO, 'document', '', estado.titulo, [barra, caja(GRUPO, 'main', '', '', [region])], { value: 'app://-/index.html' })])
  }
  return simular(archivo, 'chatgpt.exe', estado, arbol)
}

/* Un proyecto de Claude, con su chat y un hilo al lado. Cada mensaje es [mío, texto]; un plan, una
   lista de [estado, tarea] */
export function simularClaude(archivo) {
  const estado = { proyecto: 'steerbar', titulo: 'Construir Steerbar', chat: [[false, 'Hola']], borradorChat: '', trabaja: '', borrador: '', mensajes: [], uso: '5-hour limit: 12%', nueva: false, oculta: false, cerrada: false }
  const arbol = () => {
    let n = 0
    const parrafo = texto => caja(TEXTO, 'description', '', texto, [], { area: [0, 0, 600, 20] })
    const articulo = ([mio, texto]) => caja(GRUPO, 'article', 'relative', 'Message ' + ++n, Array.isArray(mio)
      ? [caja(LISTA, 'list', 'select-text', '', [mio, texto].map(([como, que]) => caja(PUNTO, 'listitem', 'grid', como + que, [parrafo(que)]))), caja(BOTON, 'button', '', 'Show 4 more')]
      : [caja(TEXTO, 'heading', 'sr-only select-none', (mio ? 'You said: ' : 'Claude responded: ') + texto.slice(0, 40)), parrafo(texto), caja(TEXTO, 'time', 'truncate', '', [parrafo('7:22 PM')]), parrafo('Wednesday, December 23, 2026'), caja(BARRA, 'toolbar', '', 'Message actions', [caja(BOTON, 'button', '', 'Reply')])])
    const trozo = (nombre, mensajes, borrador, trabaja, reposo) => [
      caja(GRUPO, 'feed', '', nombre, [...mensajes.map(articulo), ...(trabaja ? [caja(GRUPO, 'group', 'group/status flex', '', [parrafo(trabaja), parrafo('8:47 PM')])] : [])]),
      caja(CUADRO, 'textbox', 'tiptap ProseMirror', 'Write your reply to Claude', [], { value: borrador + '\n' }),
      caja(BOTON, 'button', '', 'Add'),
      caja(BOTON, 'button', '', borrador ? 'Send' : trabaja ? 'Stop' : reposo),
      caja(BOTON, 'button', '', 'Model: Opus 5.6 Max', [parrafo('Opus 5.6')], { id: 'base-ui-1' }),
      caja(BOTON, 'button', '', `Usage: ${estado.uso}, Resets Mon 3:00 AM, Compacts automatically`),
    ]
    const hilo = caja(GRUPO, 'region', '', estado.titulo, [caja(BOTON, 'button', '', 'Back'), caja(GRUPO, 'tabpanel', '', '', trozo('Thread messages', estado.mensajes, estado.borrador, estado.trabaja, 'Dictate'))])
    const barra = caja(GRUPO, 'navigation', '', 'Sidebar', [caja(BOTON, 'button', 'sb-row-main hit-row-main', 'New'), caja(BOTON, 'button', 'sb-row-main hit-row-main', 'Search')])
    const pagina = caja(DOCUMENTO, 'document', '', estado.proyecto + ' - Claude Code', estado.nueva ? [barra, caja(GRUPO, 'main', '', '', trozo('', [], estado.borrador, '', 'Dictate').slice(1))] : [barra, caja(GRUPO, 'region', '', estado.proyecto + ' chat', [caja(GRUPO, 'group', '', '', trozo('Chat messages', estado.chat, estado.borradorChat, '', 'Talk to Claude')), ...(estado.titulo ? [hilo] : [])])])
    return caja(VENTANA, '', 'Chrome_WidgetWin_1', (estado.ventana ?? estado.proyecto) + ' — Claude', [caja(DOCUMENTO, 'document', 'WebView'), pagina])
  }
  return simular(archivo, 'claude.exe', estado, arbol)
}

function simular(archivo, program, estado, arbol) {
  const hechos = archivo.replace(/\.json$/, '.hecho')
  const ventana = {
    /* Cambia lo que se ve */
    poner(cambios) {
      Object.assign(estado, cambios)
      if (estado.cerrada) return fs.rmSync(archivo, { force: true })
      fs.writeFileSync(archivo + '.nuevo', JSON.stringify({ program, hidden: estado.oculta, tree: arbol() }))
      // En Windows el lector puede tener abierta la foto anterior unos milisegundos.
      for (let attempt = 0; ; attempt++) {
        try { fs.renameSync(archivo + '.nuevo', archivo); break }
        catch (error) {
          if (process.platform !== 'win32' || !['EPERM','EBUSY'].includes(error.code) || attempt >= 8) throw error
          Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 10)
        }
      }
    },
    hechos: () => (fs.existsSync(hechos) ? fs.readFileSync(hechos, 'utf8').trim().split('\n').map(l => JSON.parse(l)) : []),
    async hasta(que) {
      const fin = Date.now() + 8000
      for (;;) {
        const hecho = ventana.hechos().find(([q]) => q === que)
        if (hecho) return hecho[1]
        if (Date.now() > fin) throw new Error(`Steerbar no ${que} en la ventana: ${JSON.stringify(ventana.hechos())}`)
        await new Promise(r => setTimeout(r, 30))
      }
    },
    olvidar: () => fs.rmSync(hechos, { force: true }),
  }
  return ventana
}
