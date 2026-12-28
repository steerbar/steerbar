import { open } from './steerbar.mjs'

const app = await open()
app.session('1', { name: 'Escríbeme algo', status: 'idle' })

app.on('message', async ({ session, text }) => {
  app.session(session, { status: 'busy' })
  const answer = 'Has dicho: ' + text      // Aquí va tu agente
  app.session(session, { status: 'idle' }, answer)
})
