'use strict'
/* Steerbar · lo que le escribes a un agente */

/* ---------- Mensajes ---------- */

/* El mensaje se ve en su conversación desde que lo mandas hasta que le llega. Si no le llega, se dice
   estés donde estés. `from`: de dónde sale volando */
async function message(id, text, from) {
  const s = sessions.get(id), a = appOf(s), command = crypto.randomUUID()
  sent.set(command, { session: id, text })
  pop(a, { type: 'ack', session: id, message: command, status: 'queued', reason: '', text, from, bad: false }, 0)
  refresh()
  const r = s?.online ? await api('/ui/send', { session: id, id: command, text }) : { ok: false, reason: tr('send.closed', { app: APPS[a].name }) }
  if (!r.ok) unsent(command, r.reason + '.')
}

function messageStatus(m) {
  const one = sent.get(m.id)
  if (!one || m.status === 'queued') return
  const a = one.app ?? appOfId(one.session)
  if (m.status === 'delivered') {
    sent.delete(m.id)
    // La suya sale en un momento y ocupa su sitio. Si no sale, se vuelve a la que toque
    if (one.session === NEW) setTimeout(() => {
      if (expected?.app !== a || state[a].pinned === NEW && state[a].draft || drafts.has(a + NEW)) return
      myTabs.delete(a + NEW)
      if (state[a].pinned === NEW) release(a)
      refresh()
    }, 8000)
    const n = state[a].notices.find(x => x.message === m.id)
    if (n) { n.status = 'delivered'; foldAfter(n, 1600) }
    return
  }
  unsent(m.id, /was stopped/.test(m.reason)
    ? tr('send.stopped', { app: APPS[a].name })
    : /removed from the queue/.test(m.reason) ? tr('send.removed') : tr('send.failed', { reason: explain(m.reason) }))
}

/* Un mensaje que no llega vuelve al cuadro de texto, si no has empezado otro */
function unsent(command, reason) {
  const { session, text, app: own } = sent.get(command), a = own ?? appOfId(session), st = state[a], n = st.notices.find(x => x.message === command)
  sent.delete(command)
  if (!st.draft) {
    Object.assign(st, { draft: text, draftFor: '', draftSession: session })
    if (session === NEW) { st.pinned = NEW; expected = null }
    if (a === app) input.value = text
  }
  if (!n) return ack(a, reason, true)
  Object.assign(n, { status: 'refused', reason, session: undefined })
  foldAfter(n, 9000)
  refresh()
}
