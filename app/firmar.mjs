// Firma una versión para que los Steerbar que ya están en marcha la instalen solos.
// Usa el formato de minisign, así que también se puede comprobar con esa herramienta.
//
//   node firmar.mjs clave <clave>                       crea la clave y su mitad pública, ventana/firma.pub
//   node firmar.mjs <clave> <Steerbar.exe> <versión>     deja Steerbar.exe.minisig al lado
//
// La clave se guarda fuera de esta carpeta y no se comparte con nadie: quien la tenga puede
// instalar lo que quiera en los ordenadores que usan Steerbar.

import { createHash, createPrivateKey, createPublicKey, generateKeyPairSync, randomBytes, sign } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'

const base64 = (...parts) => Buffer.concat(parts.map(p => Buffer.from(p))).toString('base64')
const ed25519 = (key, data) => sign(null, data, key)

const [what, ...rest] = process.argv.slice(2)
if (what === 'clave' && rest.length === 1) {
  const pem = generateKeyPairSync('ed25519').privateKey.export({ type: 'pkcs8', format: 'pem' })
  const id = randomBytes(8)
  writeFileSync(rest[0], JSON.stringify({ id: id.toString('hex'), pem }), { mode: 0o600, flag: 'wx' })
  const raw = Buffer.from(createPublicKey(pem).export({ format: 'jwk' }).x, 'base64url')
  writeFileSync(new URL('ventana/firma.pub', import.meta.url), base64('Ed', id, raw) + '\n')
} else if (rest.length === 2) {
  const [program, version] = rest
  const { id, pem } = JSON.parse(readFileSync(what, 'utf8'))
  const key = createPrivateKey(pem)
  const signature = ed25519(key, createHash('blake2b512').update(readFileSync(program)).digest())
  const comment = `Steerbar ${version}`
  writeFileSync(program + '.minisig', [
    'untrusted comment: Steerbar',
    base64('ED', Buffer.from(id, 'hex'), signature),
    `trusted comment: ${comment}`,
    base64(ed25519(key, Buffer.concat([signature, Buffer.from(comment)]))),
    '',
  ].join('\n'))
} else {
  console.error('node firmar.mjs clave <clave>\nnode firmar.mjs <clave> <Steerbar.exe> <versión>')
  process.exit(1)
}
