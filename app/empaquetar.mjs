// Prepara una versión para publicarla: compila, firma y deja en una carpeta lo que se sube a GitHub.
//
//   node app/empaquetar.mjs <clave> --en=<carpeta> [--compilado=<carpeta>] [--tauri=<tauri.js>]
//
//   Steerbar-instalador.exe    lo que descarga la gente
//   Steerbar.exe y .minisig    lo que se descargan las que ya están instaladas, para ponerse al día
//   Steerbar-plugins.zip       Hermes, Pi y las apariencias
//
// Los nombres no cambian nunca: la web y las que ya están instaladas los piden a la última publicada.
// Hace falta la herramienta de Tauri: npm install @tauri-apps/cli
import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { juntar } from '../plugins/montar.mjs'

const AQUI = path.dirname(fileURLToPath(import.meta.url)), RAIZ = path.dirname(AQUI)
const opcion = (nombre, usual) => process.argv.find(x => x.startsWith(`--${nombre}=`))?.slice(nombre.length + 3) ?? usual
const para = motivo => { console.error(motivo); process.exit(1) }
const clave = process.argv.slice(2).find(x => !x.startsWith('--')), en = opcion('en')
if (!clave || !en) para('node app/empaquetar.mjs <clave> --en=<carpeta>')
const compilado = path.resolve(opcion('compilado', path.join(AQUI, 'target'))), tauri = path.resolve(opcion('tauri', path.join(RAIZ, 'node_modules/@tauri-apps/cli/tauri.js')))

const version = fs.readFileSync(path.join(AQUI, 'Cargo.toml'), 'utf8').match(/^version = "(.+)"/m)[1]
const delPlugin = JSON.parse(fs.readFileSync(path.join(RAIZ, 'plugin/.claude-plugin/plugin.json'), 'utf8')).version
if (version !== delPlugin) para(`La app es la ${version} y su plugin de Claude, la ${delPlugin}. Tienen que coincidir.`)

// Sin esto, dentro del programa se lee la carpeta personal de quien lo compila. Y con el C de Windows
// dentro, los plugins se abren también en un ordenador recién estrenado.
// Va separado así porque una carpeta puede llevar espacios
process.env.CARGO_ENCODED_RUSTFLAGS = [`--remap-path-prefix=${os.homedir()}=~`, `--remap-path-prefix=${RAIZ}=steerbar`, '-Ctarget-feature=+crt-static'].join('\x1f')
process.env.CARGO_TARGET_DIR = compilado
const haz = (programa, ordenes, cwd) => execFileSync(programa, ordenes, { cwd, stdio: ['ignore', 'inherit', 'inherit'] })
haz('cargo', ['build', '--release', '--locked', '-p', 'steerbar'], AQUI)

const programa = path.join(compilado, 'release/Steerbar.exe')
function sinDecirDeQuien(archivo) {
  const dentro = fs.readFileSync(archivo).toString('latin1').toLowerCase(), casa = os.homedir().toLowerCase()
  if ([casa, casa.replaceAll('\\', '/')].some(x => dentro.includes(x))) para(`Dentro de ${path.basename(archivo)} se lee ${os.homedir()}`)
}
// Cargo lo llama en minúsculas, y así saldría en la carpeta de cada persona
fs.renameSync(programa, programa + '.tmp')
fs.renameSync(programa + '.tmp', programa)
const instaladores = path.join(compilado, 'release/bundle/nsis')
fs.rmSync(instaladores, { recursive: true, force: true })
haz(process.execPath, [tauri, 'bundle', '--bundles', 'nsis', '--ci'], path.join(AQUI, 'ventana'))

sinDecirDeQuien(programa)
fs.mkdirSync(en, { recursive: true })
const sale = nombre => path.join(path.resolve(en), nombre)
fs.copyFileSync(path.join(instaladores, fs.readdirSync(instaladores).find(x => x.endsWith('.exe'))), sale('Steerbar-instalador.exe'))
fs.copyFileSync(programa, sale('Steerbar.exe'))
haz(process.execPath, [path.join(AQUI, 'firmar.mjs'), clave, sale('Steerbar.exe'), version], RAIZ)

process.env.CARGO_TARGET_DIR = path.join(compilado, 'plugins')
const plugins = fs.mkdtempSync(path.join(os.tmpdir(), 'steerbar-plugins-')), zip = sale('Steerbar-plugins.zip')
try {
  const cuales = juntar(plugins)
  for (const id of cuales) for (const nombre of fs.readdirSync(path.join(plugins, id))) if (nombre.endsWith('.exe')) sinDecirDeQuien(path.join(plugins, id, nombre))
  fs.copyFileSync(path.join(RAIZ, 'plugins/LICENSE'), path.join(plugins, 'LICENSE'))
  fs.rmSync(zip, { force: true })
  // El de Windows, que sabe hacer zips: el de Git Bash, no
  haz(path.join(process.env.SystemRoot, 'System32/tar.exe'), ['-a', '-c', '-f', zip, ...cuales, 'LICENSE'], plugins)
} finally { fs.rmSync(plugins, { recursive: true, force: true }) }

console.log(`Steerbar ${version}, en ${path.resolve(en)}:`)
for (const nombre of fs.readdirSync(en)) console.log(`  ${nombre} · ${(fs.statSync(sale(nombre)).size / 1e6).toFixed(1)} MB`)
