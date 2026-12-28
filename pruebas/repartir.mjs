// Pasa las pruebas de punta a punta repartidas en varios procesos. Cada una monta su propio núcleo,
// con su puerto y su carpeta, así que no se estorban. De una en una tardan un cuarto de hora.
//
//     node repartir.mjs [parte del nombre] [--a-la-vez=6]
//
// Con el ordenador ocupado, alguna puede llegar tarde a lo que espera. Por eso las que fallan se
// repiten a solas antes de darlas por malas.
import { spawn } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const AQUI = path.dirname(fileURLToPath(import.meta.url))
const opciones = process.argv.slice(2)
const aLaVez = Number(opciones.find(x => x.startsWith('--a-la-vez='))?.split('=')[1]) || Math.max(2, Math.min(6, Math.floor(os.cpus().length / 2) - 1))
const filtro = opciones.filter(x => !x.startsWith('--')).join(' ').toLowerCase()

const literal = texto => texto.replace(/[.*+?^${}()|[\]\\/]/g, '\\$&')

/* Los nombres se leen del propio archivo. Si no se encuentran, el archivo va entero. */
function pruebasDe(archivo) {
  const texto = fs.readFileSync(path.join(AQUI, archivo), 'utf8')
  return [...texto.matchAll(/^test\((['"`])((?:\\.|(?!\1).)+)\1/gm)].map(m => m[2].replace(/\\(.)/g, '$1'))
}

function pasar({ archivo, nombre }) {
  const patron = nombre ? ['--test-name-pattern=^' + literal(nombre) + '$'] : []
  return new Promise(listo => {
    const empieza = Date.now()
    const hijo = spawn(process.execPath, ['--test', '--test-reporter=tap', '--test-timeout=120000', ...patron, archivo], { cwd: AQUI, env: process.env, stdio: ['ignore', 'pipe', 'pipe'] })
    let salida = ''
    for (const de of [hijo.stdout, hijo.stderr]) de.on('data', d => { salida += d })
    hijo.on('exit', codigo => {
      const saltada = /# skipped [1-9]/.test(salida) && !/# pass [1-9]/.test(salida)
      listo({ archivo, nombre, bien: codigo === 0, saltada, segundos: (Date.now() - empieza) / 1000, salida })
    })
  })
}

async function repartir(lista, cuantas) {
  const hechas = [], cola = [...lista]
  await Promise.all(Array.from({ length: Math.min(cuantas, cola.length) }, async () => {
    while (cola.length) {
      const r = await pasar(cola.shift())
      hechas.push(r)
      console.log(`${r.saltada ? '–' : r.bien ? '✔' : '✖'} ${r.nombre ?? r.archivo} (${r.segundos.toFixed(1)} s)`)
    }
  }))
  return hechas
}

const todas = fs.readdirSync(AQUI).filter(f => f.endsWith('.test.mjs')).flatMap(archivo => {
  const nombres = pruebasDe(archivo)
  return nombres.length ? nombres.map(nombre => ({ archivo, nombre })) : [{ archivo }]
}).filter(({ archivo, nombre = '' }) => (archivo + ' ' + nombre).toLowerCase().includes(filtro))

const empieza = Date.now()
console.log(`${todas.length} pruebas, ${aLaVez} a la vez`)
const primeras = await repartir(todas, aLaVez)
const dudosas = primeras.filter(r => !r.bien)
if (dudosas.length) console.log(`\nRepito a solas ${dudosas.length}:`)
const malas = (await repartir(dudosas, 1)).filter(r => !r.bien)

const saltadas = primeras.filter(r => r.saltada).length
console.log(`\n${todas.length - malas.length - saltadas} bien, ${malas.length} mal, ${saltadas} saltadas, en ${Math.round((Date.now() - empieza) / 1000)} s`)
for (const r of malas) {
  const lineas = r.salida.split('\n'), donde = lineas.findIndex(l => /^\s+error:/.test(l))
  const detalle = donde < 0 ? r.salida.slice(-600) : lineas.slice(donde, donde + 12).join('\n')
  console.log(`\n✖ ${r.archivo} · ${r.nombre ?? 'entero'}\n${detalle}`)
}
process.exitCode = malas.length ? 1 : 0
