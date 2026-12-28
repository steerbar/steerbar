// La prueba de que al otro lado está Steerbar: un HMAC-SHA256 (RFC 2104) con la clave que comparten.
// Está escrito aquí para no depender de lo que haya donde se ejecuta el plugin.

const primes = []
for (let n = 2; primes.length < 64; n++) if (primes.every(p => n % p)) primes.push(n)
const bits = x => ((x - Math.floor(x)) * 2 ** 32) >>> 0
const START = primes.slice(0, 8).map(p => bits(Math.sqrt(p)))
const ROUNDS = primes.map(p => bits(Math.cbrt(p)))
const turn = (x, n) => (x >>> n) | (x << (32 - n))

/** @param {number[]} bytes */
export function sha256(bytes) {
  const all = [...bytes, 0x80]
  while (all.length % 64 !== 56) all.push(0)
  const length = bytes.length * 8
  for (let shift = 56; shift >= 0; shift -= 8) all.push(Math.floor(length / 2 ** shift) % 256)
  const hash = [...START]
  for (let at = 0; at < all.length; at += 64) {
    const w = []
    for (let i = 0; i < 64; i++) {
      if (i < 16) { w.push((all[at + i * 4] << 24) | (all[at + i * 4 + 1] << 16) | (all[at + i * 4 + 2] << 8) | all[at + i * 4 + 3]); continue }
      const a = w[i - 15], b = w[i - 2]
      w.push((w[i - 16] + (turn(a, 7) ^ turn(a, 18) ^ (a >>> 3)) + w[i - 7] + (turn(b, 17) ^ turn(b, 19) ^ (b >>> 10))) | 0)
    }
    let [a, b, c, d, e, f, g, h] = hash
    for (let i = 0; i < 64; i++) {
      const one = (h + (turn(e, 6) ^ turn(e, 11) ^ turn(e, 25)) + ((e & f) ^ (~e & g)) + ROUNDS[i] + w[i]) | 0
      const two = ((turn(a, 2) ^ turn(a, 13) ^ turn(a, 22)) + ((a & b) ^ (a & c) ^ (b & c))) | 0
      ;[h, g, f, e, d, c, b, a] = [g, f, e, (d + one) | 0, c, b, a, (one + two) | 0]
    }
    ;[a, b, c, d, e, f, g, h].forEach((x, i) => { hash[i] = (hash[i] + x) | 0 })
  }
  return hash.flatMap(x => [x >>> 24, (x >>> 16) & 255, (x >>> 8) & 255, x & 255])
}

const bytesOf = text => [...text].map(c => c.charCodeAt(0))
const hex = bytes => bytes.map(b => b.toString(16).padStart(2, '0')).join('')

/** La clave y el texto, sin acentos ni emojis */
export function hmac(key, text) {
  let own = bytesOf(key)
  if (own.length > 64) own = sha256(own)
  while (own.length < 64) own.push(0)
  return hex(sha256([...own.map(b => b ^ 0x5c), ...sha256([...own.map(b => b ^ 0x36), ...bytesOf(text)])]))
}

export const proof = (token, port, nonce) => hmac(token, `steerbar:${port}:${nonce}`)

/** Una pregunta que no se ha hecho nunca */
export function newNonce() {
  const bytes = new Uint8Array(24)
  if (globalThis.crypto?.getRandomValues) globalThis.crypto.getRandomValues(bytes)
  else bytes.forEach((_, i) => { bytes[i] = Math.random() * 256 })
  return hex([...bytes])
}
