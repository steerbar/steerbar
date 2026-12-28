// En qué se va el tiempo de cada turno y cuántos tokens escribe el modelo. Aquí solo se
// apuntan hechos: los tokens de un paso los da Claude al terminarlo, y hasta entonces
// Steerbar los estima con lo que lleva escrito.

const MAX_STEPS = 60

/* phase, lo que hace la conversación principal: wait (espera al modelo), think, write, tool,
   you (te espera a ti) o '' si no hay turno; `at`, desde cuándo.
   spent, los milisegundos de cada fase en este turno. steps, los últimos pasos de todos. */
export const newPace = () => ({ tokens: 0, phase: '', at: 0, spent: {}, steps: [] })

export function enter(pace, phase, at) {
  if (pace.phase) pace.spent[pace.phase] = (pace.spent[pace.phase] ?? 0) + Math.max(0, at - pace.at)
  Object.assign(pace, { phase, at })
}

/* Un paso a medio escribir: chars, lo que ha salido; think, los milisegundos que ha pasado
   pensando, y since, desde cuándo si sigue en ello. */
export const newPen = (id, at) => ({ id, at, first: 0, kind: '', chars: 0, think: 0, since: 0 })

// Los modelos nuevos piensan sin enseñarlo: antes del texto solo llegan avisos internos
export const doing = (pen, chunk) =>
  chunk.kind === 'text' || chunk.kind === 'tool' || chunk.kind === 'input' ? 'write' : chunk.kind === 'thinking' ? 'think' : pen.kind || 'think'

export function turnPen(pen, kind, at) {
  pen.first ||= at
  if (pen.since) pen.think += at - pen.since
  pen.since = kind === 'think' ? at : 0
  pen.kind = kind
}

export function stepDone(pace, pen, tokens, at) {
  turnPen(pen, '', at)
  pace.tokens += tokens
  pace.steps = [...pace.steps, { at, ms: at - pen.at, wait: pen.first - pen.at, think: pen.think, chars: pen.chars, tokens }].slice(-MAX_STEPS)
}
