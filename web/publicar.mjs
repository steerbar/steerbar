// Publica la web: la monta y sube lo que hay en web/listo a su propio repositorio, y nada más. Ese
// repositorio es público. El código de Steerbar está en otro, y de aquí no sale.
//
//   node web/publicar.mjs "Qué ha cambiado"
//
// En un ordenador nuevo, Windows pide entrar en GitHub: eso lo hace la persona.
import { spawnSync } from 'node:child_process'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { para, subir } from '../subir.mjs'

const AQUI = path.dirname(fileURLToPath(import.meta.url)), LISTO = path.join(AQUI, 'listo'), HISTORIA = path.join(AQUI, '.publicada')
const opcion = nombre => process.argv.find(x => x.startsWith(`--${nombre}=`))?.slice(nombre.length + 3)
const A = opcion('a') ?? 'https://github.com/steerbar/steerbar.github.io.git'        // `--a=` es para probarlo con otro
const mensaje = process.argv.slice(2).find(x => !x.startsWith('--'))
if (!mensaje) para('Falta decir qué ha cambiado: node web/publicar.mjs "Qué ha cambiado"')

const monta = spawnSync(process.execPath, [path.join(AQUI, 'montar.mjs')], { encoding: 'utf8' })
if (monta.status) para(monta.stderr)

// La historia va fuera de la carpeta de la web, que se vacía cada vez que se monta.
subir({ carpeta: LISTO, historia: opcion('historia') ?? HISTORIA, a: A, mensaje })
