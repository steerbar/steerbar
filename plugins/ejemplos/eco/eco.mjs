// Un agente entero en unas líneas. Donde pone «Aquí va tu agente», llama al tuyo.
import { open } from './steerbar.mjs'

const app = await open()
const wait = ms => new Promise(r => setTimeout(r, ms))
let count = 0

app.session('1', { name: 'Prueba a escribirme', project: 'Eco', status: 'idle' })

app.on('message', ({ session, text }) => work(session, text))

app.on('new', ({ text }) => {
  const session = String(++count + 1)
  app.session(session, { name: text.slice(0, 40), project: 'Eco' })
  work(session, text)
  return session
})

async function work(session, text) {
  const plan = ['Leer tu mensaje', 'Pedirte permiso', 'Contestarte']
  const step = n => app.session(session, { status: n < plan.length ? 'busy' : 'idle', tasks: plan.map((subject, i) => ({ id: String(i), subject, status: i < n ? 'completed' : i === n ? 'in_progress' : 'pending' })) })

  step(0)
  await wait(600)
  step(1)
  const answer = await app.ask(session, { tool: 'Bash', input: { command: 'echo ' + JSON.stringify(text), description: 'Repetir lo que has escrito' } })
  const yes = ['once', 'session', 'always'].includes(answer?.action)

  // Aquí va tu agente. Mientras escribe, cuenta lo que lleva: la tarjeta lo enseña letra a letra
  step(2)
  const words = (yes ? `Me has dicho: **${text}**` : 'Vale, no lo repito.').split(' ')
  for (let i = 1; i <= words.length; i++) {
    app.session(session, {}, words.slice(0, i).join(' '))
    await wait(60)
  }
  step(3)
}
