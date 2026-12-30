// Deja listos los plugins que vienen con Steerbar: compila los que son un programa y junta cada uno
// en su carpeta, tal como hay que copiarla.
//
//   node plugins/montar.mjs [carpeta]            en plugins/listos o donde se diga
//   node plugins/montar.mjs --instalar           y además los pone en el Steerbar de este ordenador
//   node plugins/montar.mjs --rapido [carpeta]   sin optimizar, para probar
//   node plugins/montar.mjs --ejemplos [carpeta] los de ejemplo, cada uno con la pieza que necesita
//
// Uno que ya estuviera puesto no se enciende ni se apaga aquí: si su carpeta cambia, Steerbar le pide
// a la persona que lo dé por bueno.
import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const AQUI = path.dirname(fileURLToPath(import.meta.url))
/** Los que se ofrecen a la gente. El motor de HyperGlass Live solo existe para Windows */
export const SALEN = ['notas', 'hermes', ...(process.platform === 'win32' ? ['hyperglass-live'] : [])]
/** Los demás que haya en esta carpeta, sin terminar: se compilan y se prueban, pero no se reparten */
export const SIN_ACABAR = fs.readdirSync(AQUI).filter(id => id !== 'hyperglass-live' && !SALEN.includes(id) && fs.existsSync(path.join(AQUI, id, 'steerbar.json')))
const TODOS = [...SALEN, ...SIN_ACABAR]
const EXE = process.platform === 'win32' ? '.exe' : ''
const DE_CASA = new Set(['src', 'target', 'Cargo.toml', 'Cargo.lock'])
const PIEZAS = ['.mjs', '.py']

/** Los de ejemplo. Su copia de la pieza de `kit` se pone aquí para no tenerla repetida en el proyecto. */
export function ejemplos(destino) {
  const carpeta = path.join(AQUI, 'ejemplos'), todos = fs.readdirSync(carpeta)
  for (const id of todos) {
    const de = path.join(carpeta, id), a = path.join(destino, id), archivos = fs.readdirSync(de)
    fs.rmSync(a, { recursive: true, force: true })
    fs.cpSync(de, a, { recursive: true })
    for (const fin of PIEZAS) if (archivos.some(nombre => nombre.endsWith(fin))) fs.copyFileSync(path.join(AQUI, 'kit', 'steerbar' + fin), path.join(a, 'steerbar' + fin))
  }
  return todos
}

/** Compila lo que haya en una carpeta y dice dónde ha quedado */
function compilar(cwd, rapido) {
  const cargo = (...ordenes) => execFileSync('cargo', ordenes, { cwd, stdio: ['ignore', 'pipe', 'inherit'], maxBuffer: 1 << 26 }).toString()
  cargo('build', '--quiet', '--locked', ...(rapido ? [] : ['--release']))
  return path.join(JSON.parse(cargo('metadata', '--no-deps', '--format-version', '1')).target_directory, rapido ? 'debug' : 'release')
}

export function juntar(destino, { rapido = false, cuales = SALEN } = {}) {
  const juntos = compilar(AQUI, rapido)
  for (const id of cuales) {
    const de = path.join(AQUI, id), a = path.join(destino, id)
    fs.rmSync(a, { recursive: true, force: true })
    fs.mkdirSync(a, { recursive: true })
    for (const nombre of fs.readdirSync(de)) if (!DE_CASA.has(nombre)) fs.cpSync(path.join(de, nombre), path.join(a, nombre), { recursive: true })
    if (!fs.existsSync(path.join(de, 'Cargo.toml'))) continue
    // El que va aparte de los demás es el que lleva su propia lista de versiones
    const hecho = fs.existsSync(path.join(de, 'Cargo.lock')) ? compilar(de, rapido) : juntos
    fs.copyFileSync(path.join(hecho, id + EXE), path.join(a, id + EXE))
  }
  return cuales
}

function instalar(listos) {
  const casa = process.env.STEERBAR_DIR || path.join(os.homedir(), '.steerbar'), carpeta = path.join(casa, 'plugins'), ajustes = path.join(casa, 'plugins.json')
  fs.mkdirSync(carpeta, { recursive: true })
  const guardado = fs.existsSync(ajustes) ? JSON.parse(fs.readFileSync(ajustes, 'utf8')) : {}
  guardado.on ??= {}
  for (const id of TODOS) {
    const a = path.join(carpeta, id), nuevo = !fs.existsSync(a)
    try {
      fs.cpSync(path.join(listos, id), a, { recursive: true })
    } catch (e) {
      console.log(`${id}: no se ha podido copiar (${e.code}). Si está encendido, apágalo en Steerbar y vuelve a probar.`)
      continue
    }
    // Los agentes, encendidos y sin huella: Steerbar apunta la que tengan al abrirse. Solo la primera vez, que es
    // cuando se instalan
    if (nuevo && JSON.parse(fs.readFileSync(path.join(listos, id, 'steerbar.json'), 'utf8')).agent) guardado.on[id] ??= ''
    console.log(`${id}: ${nuevo ? 'puesto' : 'cambiado'}`)
  }
  fs.writeFileSync(ajustes, JSON.stringify(guardado, null, 2))
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) {
  const ordenes = process.argv.slice(2), destino = path.resolve(ordenes.find(o => !o.startsWith('--')) ?? path.join(AQUI, 'listos'))
  if (ordenes.includes('--ejemplos')) ejemplos(destino)
  else juntar(destino, { rapido: ordenes.includes('--rapido'), cuales: TODOS })
  console.log('Listos en ' + destino)
  if (ordenes.includes('--instalar')) instalar(destino)
}
