// Utilidades sin acceso a Claude Code: solo transforman datos.

export const basename = path => path.split(/[\\/]/).filter(Boolean).at(-1) ?? path

// …/.claude/projects/<proyecto>/<sesión>.jsonl → …/.claude
export const configDir = transcript => /^(.*)[\\/]projects[\\/][^\\/]+[\\/][^\\/]+$/.exec(transcript ?? '')?.[1] ?? ''

export const clip = (text, max) => {
  const line = text.replace(/\s+/g, ' ').trim()
  return line.length > max ? line.slice(0, max - 1) + '…' : line
}

// De los datos de una herramienta solo viaja lo que sirve para decir qué está haciendo
const SHOWN = ['command', 'description', 'file_path', 'notebook_path', 'path', 'pattern', 'glob', 'url', 'query', 'skill', 'subagent_type', 'subject', 'prompt', 'name', 'app', 'apps', 'reason']
export function shortInput(input) {
  const out = {}
  for (const key of SHOWN) {
    const value = Array.isArray(input?.[key]) ? input[key].map(x => x?.displayName ?? x).filter(x => typeof x === 'string').join(', ') : input?.[key]
    if (typeof value === 'string') out[key] = clip(value, 300)
  }
  return out
}

export const sameInput = (a, b) => JSON.stringify(a) === JSON.stringify(b)

/* El plan que Claude enseña en la app de escritorio, después de una llamada suya. Cada una trae
   la lista entera, o solo qué puntos ha acabado y cuál empieza, contando desde 1. */
export const PLAN = /^mcp__ccd_turn__(update_plan|wrap_up)$/
export function planAfter(plan, { tool, input }) {
  const { items, advance, done = [], start } = input
  if (items) return items.map((t, i) => ({ id: String(i + 1), subject: t.content, active: '', status: t.status }))
  const next = plan.map(t => ({ ...t })), set = (t, status) => { if (t) t.status = status }
  const now = next.findIndex(t => t.status === 'in_progress')
  if (advance || tool.endsWith('wrap_up')) set(next[now], 'completed')
  if (advance) set(next.find((t, i) => i > now && t.status === 'pending'), 'in_progress')
  for (const n of done) set(next[n - 1], 'completed')
  if (start) set(next[start - 1], 'in_progress')
  return next
}
