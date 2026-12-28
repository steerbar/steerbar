// Publica el código en github.com/steerbar/steerbar, que es público. Sube los archivos de PUBLICO que
// están en git, y nada más: ni las notas de trabajo, ni la historia de aquí.
//
//   node publicar.mjs "Qué ha cambiado"        lo sube
//   node publicar.mjs --ver                    solo lo deja en .publico, para mirarlo antes
import { spawnSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { para, subir } from './subir.mjs'

const AQUI = path.dirname(fileURLToPath(import.meta.url)), LISTO = path.join(AQUI, '.publico'), HISTORIA = path.join(AQUI, '.publicado')
const PUBLICO = ['README.md', 'LEEME.md', 'LICENSE', '.gitignore', 'publicar.mjs', 'subir.mjs', 'app', 'interfaz', 'plugin', 'plugins', 'pruebas', 'web', 'diseno']
const NUESTRO = ['web/LEEME.md']        // cómo se publica la web y de quién es el dominio
const opcion = nombre => process.argv.find(x => x.startsWith(`--${nombre}=`))?.slice(nombre.length + 3)
const mensaje = process.argv.slice(2).find(x => !x.startsWith('--')), ver = process.argv.includes('--ver')
if (!mensaje && !ver) para('Falta decir qué ha cambiado: node publicar.mjs "Qué ha cambiado"')

const git = (...orden) => spawnSync('git', ['-c', 'core.quotepath=off', ...orden], { cwd: AQUI, encoding: 'utf8' }).stdout
if (git('status', '--porcelain', '--', ...PUBLICO).trim()) para('Hay cambios sin guardar en git: guárdalos antes, para que se publique lo que se ha probado.')
fs.rmSync(LISTO, { recursive: true, force: true })
const archivos = git('ls-files', '--', ...PUBLICO).trim().split('\n').filter(x => !NUESTRO.includes(x))
// Un descuido aquí no se puede deshacer: lo que se publica, publicado queda
const AJENO = [
  ['la carpeta de alguien', new RegExp(`[/\\\\]Users[/\\\\]+${os.userInfo().username}\\b`, 'i')],
  ['un correo', /\b[\w.+-]+@(?!users\.noreply\.github\.com|example\.)[\w-]+\.(?:com|es|net|org|io|bar)\b/i],
  ['una clave privada', /-----BEGIN [A-Z ]*PRIVATE KEY-----/],
  ['un token', /\b(?:gh[pousr]_\w{30,}|github_pat_\w{30,}|sk-[\w-]{24,})/],
]
const vistos = []
for (const archivo of archivos) {
  const datos = fs.readFileSync(path.join(AQUI, archivo)), texto = datos.toString('latin1')
  for (const [que, patron] of AJENO) { const hay = texto.match(patron); if (hay) vistos.push(`${archivo}: ${que} (${hay[0].slice(0, 60)})`) }
  fs.mkdirSync(path.dirname(path.join(LISTO, archivo)), { recursive: true })
  fs.writeFileSync(path.join(LISTO, archivo), datos)
}
if (vistos.length) para('No se publica. Parece que hay cosas que no deberían salir:\n' + vistos.join('\n'))
if (ver) console.log(`${archivos.length} archivos en ${LISTO}`)
else subir({ carpeta: LISTO, historia: opcion('historia') ?? HISTORIA, a: opcion('a') ?? 'https://github.com/steerbar/steerbar.git', mensaje })
