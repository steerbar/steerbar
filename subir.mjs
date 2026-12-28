// Sube una carpeta, tal como está, a un repositorio público de Steerbar. Lo usan publicar.mjs (el
// código) y web/publicar.mjs (la web). Cada uno tiene su propia historia: la de trabajo, con sus
// notas y sus nombres, no sale de aquí.
import { spawnSync } from 'node:child_process'
import fs from 'node:fs'

export const para = motivo => { console.error(motivo); process.exit(1) }

export function subir({ carpeta, historia, a, mensaje }) {
  const git = (...orden) => spawnSync('git', orden, { encoding: 'utf8', cwd: carpeta, env: { ...process.env, GIT_DIR: historia, GIT_WORK_TREE: carpeta, GIT_TERMINAL_PROMPT: '0' } })
  const haz = (...orden) => { const r = git(...orden); if (r.status) para(`git ${orden[0]}: ${r.stderr.trim()}`); return r.stdout.trim() }
  if (!fs.existsSync(historia)) haz('init', '-q', '-b', 'main')
  // Quien firma es Steerbar, para que no salga el correo de nadie. Y los archivos suben tal como están
  for (const [k, v] of Object.entries({ 'user.name': 'Steerbar', 'user.email': 'steerbar@users.noreply.github.com', 'core.autocrlf': 'false' })) haz('config', k, v)

  // Se sigue desde lo que ya haya publicado: así nunca hay que machacar nada
  const antes = git('ls-remote', '--heads', a, 'main')
  if (antes.status) para(`No se llega a ${a}. ¿Está creado el repositorio?\n${antes.stderr.trim()}`)
  if (antes.stdout.trim()) { haz('fetch', '-q', a, 'main'); haz('update-ref', 'refs/heads/main', 'FETCH_HEAD') }
  haz('add', '-A')
  if (git('diff', '--cached', '--quiet').status) haz('commit', '-q', '-m', mensaje)
  // Se mira contra lo publicado: si la vez anterior no llegó a subir, queda por subir
  if (antes.stdout.startsWith(haz('rev-parse', 'HEAD'))) return console.log('No ha cambiado nada: ya está publicado así.')
  haz('push', '-q', a, 'main')
  console.log(`Publicado: ${haz('ls-files').split('\n').length} archivos en ${a}`)
}
