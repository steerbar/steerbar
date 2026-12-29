'use strict'
/* Steerbar · las caras y los dibujos
   Todo se hace con los tres guiones del logo: el ojo izquierdo, el ojo derecho y la boca. Cada uno es [x, y, largo, grosor,
   giro, curva, redondez], desde su centro y en un lienzo de 100 × 62. La redondez va de 0, una curva suave, a 1, medio
   círculo. Aquí están las poses; qué sale y cuándo lo lleva cara.js. El editor de las caras usa este mismo archivo: lo que
   se cambie aquí se ve en los dos sitios. */
const Gestures = (() => {
  const TURN = Math.PI * 2
  const unit = t => Math.max(0, Math.min(1, t))
  const soft = t => { t = unit(t); return t * t * (3 - 2 * t) }
  /* De 0 a 1 entre `a` y `b`, y de vuelta a 0 entre `c` y `d` */
  const between = (t, a, b, c, d) => soft((t - a) / (b - a)) - soft((t - c) / (d - c))
  /* Una subida y una bajada alrededor de `middle` */
  const wave = (t, middle, half) => Math.sin(Math.PI * unit(.5 + (t - middle) / (2 * half))) ** 2

  const pose = strokes => strokes.map(s => [...s, 0, 0, 0].slice(0, 7))
  const LOGO = pose([[21, 18.5, 34, 17], [79, 18.5, 34, 17], [63, 42.5, 34, 17]])
  const face = (left, right, mouth = LOGO[2]) => pose([left, right, mouth])
  const mix = (a, b, t) => a.map((s, j) => s.map((v, k) => v + (b[j][k] - v) * t))

  /* ---------- Las caras ---------- */

  /* Las poses por las que pasa y cuándo llega a cada una. Salen siempre del logo. Donde se repite una, está quieta. */
  function gesture(ms, keys, still = LOGO) {
    keys = [[0, LOGO], ...keys]
    const now = t => Math.max(0, keys.findLastIndex(([at]) => at <= t))
    return {
      ms, still,
      at(t) {
        const i = now(t), [from, a] = keys[i], [to, b] = keys[i + 1] ?? keys[i]
        return a === b ? a : mix(a, b, soft((t - from) / (to - from)))
      },
      /* Hasta cuándo sigue como está: mientras tanto no hay nada que dibujar */
      until(t) {
        const i = now(t), next = keys[i + 1]
        return !next ? ms : next[1] === keys[i][1] ? next[0] : t
      },
    }
  }

  const SHUT = face([21, 19.7, 34, 5], [79, 19.7, 34, 5])
  const HEAVY = face([21, 21.4, 34, 6.7], [79, 21.4, 34, 6.7])
  const WINCE = face([21, 22, 34, 5], [79, 22, 34, 5], [63, 44.8, 34, 17])
  const ONE_EYE = face([23.3, 14.5, 27.1, 25], [77.9, 22.5, 31.7, 6.7, -4.6], [61.9, 44.2, 24.8, 14.7, -5.7])
  const BOTH_EYES = face([23.3, 14.5, 27.1, 23.9], [76.7, 14.5, 27.1, 23.9], [61.9, 44.2, 26, 14.7])
  // Al leer, la boca llega después que los ojos
  const READ_EYES = face([32.5, 19.1, 35.2, 11.3], [83.6, 17.9, 27.1, 11.3])
  const READ_RIGHT = face([32.5, 19.1, 35.2, 11.3], [83.6, 17.9, 27.1, 11.3], [68.8, 41.9, 29.4, 13.6, -4.6])
  const READ_LEFT = face([16.4, 19.1, 35.2, 11.3], [67.5, 17.9, 27.1, 11.3], [58.4, 41.9, 29.4, 13.6, -4.6])
  const UP_EYES = face([19.9, 11, 26, 19.3], [68.7, 9.9, 28.3, 17])
  const UP = face([19.9, 11, 26, 19.3], [68.7, 9.9, 28.3, 17], [66.5, 44.2, 20.2, 15.8, 11.5])
  const UP_RIGHT = face([31.4, 12.2, 26, 19.3], [80.2, 11, 28.3, 17], [78, 45.4, 20.2, 15.8, 11.5])
  const WIDE = face([24.5, 14.5, 24.8, 28.5], [75.6, 14.5, 24.8, 28.5], [58.4, 46.5, 30.6, 15.8])
  const BROW_EYES = face([22.2, 23.7, 34, 11.3, 8], [77.9, 11, 29.4, 25, -9.2])
  const BROW = face([22.2, 23.7, 34, 11.3, 8], [77.9, 11, 29.4, 25, -9.2], [61.9, 45.4, 24.8, 13.5, 16.1])
  const GLAD_EYES = face([22.2, 16.8, 31.7, 10.1, 0, -6.9], [77.9, 16.8, 31.7, 10.1, -4.6, -6.9])
  const SMILE = face([22.2, 16.8, 31.7, 10.1, 0, -6.9], [77.9, 16.8, 31.7, 10.1, -4.6, -6.9], [61.9, 41.9, 35.2, 11.3, -13.8, 8.4])
  const OOPS = face([25.6, 16.8, 31.7, 11.3, -23], [74.4, 16.8, 31.7, 11.3, 23], [59.6, 45.4, 28.3, 11.3, 4.6, -7])
  const OOPS_LEFT = face([22.2, 16.8, 31.7, 11.3, -23], [71, 16.8, 31.7, 11.3, 23], [56.1, 45.4, 28.3, 11.3, 4.6, -7])
  const DROWSY = face([21.5, 20.2, 33, 13, .5, 1.5], [78.5, 20.2, 33, 13, -.5, 1.5], [63, 42.7, 31.5, 15, -2])
  const ASLEEP = face([22.2, 22.5, 31.7, 7.8, 1.2, 3.5], [77.9, 22.5, 31.7, 7.8, -1.1, 3.5], [63, 43.1, 28.3, 12.4, -4.6])
  const GLANCE = face([27.9, 15.6, 30.6, 17], [83.6, 14.5, 29.4, 17])
  const WINK_EYES = face([27.9, 14.5, 31.7, 19.3], [80.2, 20.2, 29.4, 6.7, -8, -3.4])
  const WINK = face([27.9, 14.5, 31.7, 19.3], [80.2, 20.2, 29.4, 6.7, -8, -3.4], [66.5, 41.9, 31.7, 11.3, -14.9, 5.6])
  const WINKED = face([27.9, 15.6, 30.6, 17], [83.6, 14.5, 29.4, 17], [66.5, 41.9, 31.7, 11.3, -14.9, 5.6])
  const LISTEN = face([21, 16.8, 28.3, 19.3], [79, 16.8, 28.3, 19.3], [60.7, 44.2, 19.1, 15.9])
  const GASP = face([24.5, 11.6, 20.2, 30.8], [75.5, 11.6, 20.2, 30.8], [58.4, 46.5, 19.1, 27.9])

  /* El saltito de cuando termina: es el de siempre, y los tres guiones van uno detrás de otro */
  const jump = t => LOGO.map(([x, y, w, h], j) => {
    const lag = 35 / 1500, u = unit((t / 1500 - j * lag) / (1 - 2 * lag)), p = (...times) => between(u, ...times)
    const up = 2 * p(.05, .13, .14, .21) - 6.7 * p(.15, .31, .33, .5) + 1.5 * p(.43, .52, .535, .64)
    if (j === 2) return [x, y + up, w * (1 + .09 * p(.24, .34, .49, .62)), h, 0, 0, 0]
    return [x, y + up, w, h * (1 - .38 * p(.04, .13, .14, .23) - .15 * p(.42, .52, .54, .67)), 0, 0, 0]
  })
  /* Primero se abren los ojos y la boca cae un instante después */
  function gasp(t) {
    const [left, right] = mix(LOGO, GASP, between(t, 110, 255, 695, 990)), mouth = mix(LOGO, GASP, between(t, 200, 366, 760, 1080))[2]
    const blink = 10 * (wave(t, 90, 90) + wave(t, 1010, 95))
    left[3] -= blink
    right[3] -= blink
    mouth[1] += 1.8 * wave(t, 365, 115)
    return [left, right, mouth]
  }
  /* Los ojos de cuando habla: mira a un lado, parpadea y acompaña lo que dice. La boca va con la voz. */
  function chat(t) {
    const aside = between(t, 75, 215, 450, 625), beat = wave(t, 1450, 170) + .73 * wave(t, 1780, 125) + .9 * wave(t, 2230, 175)
    const blink = 11 * (wave(t, 900, 112) + wave(t, 3300, 112))
    return face([21 + 3.9 * aside, 18.5 - 3.2 * aside - 2.4 * beat, 34, 17 + 1.8 * beat - blink], [79 + 2.6 * aside, 18.5 + .8 * aside - 2.4 * beat, 34, 17 + 1.2 * beat - blink])
  }

  const FACES = {
    idle: gesture(4300, [[1750, LOGO], [1850, HEAVY], [1930, HEAVY], [2020, SHUT], [2090, LOGO]]),
    loading: gesture(2100, [[90, SHUT], [260, SHUT], [370, ONE_EYE], [475, ONE_EYE], [592, BOTH_EYES], [745, BOTH_EYES], [1000, LOGO]]),
    working: gesture(2450, [[150, face([21, 19.7, 34, 10.1], [79, 19.7, 34, 10.1])], [285, READ_EYES], [375, READ_RIGHT], [775, READ_RIGHT], [925, READ_LEFT], [1600, READ_LEFT], [1780, LOGO]], READ_RIGHT),
    thinking: gesture(2800, [[135, SHUT], [285, UP_EYES], [435, UP], [1250, UP], [1410, UP_RIGHT], [1750, UP_RIGHT], [1860, SHUT], [2010, LOGO]], UP),
    // Estas no vuelven: se relajan un poco y así se quedan, hasta que pase otra cosa
    permission: gesture(1000, [[85, face([21, 19.7, 34, 9], [79, 19.7, 34, 9])], [200, WIDE], [440, WIDE], [610, mix(LOGO, WIDE, .69)]]),
    question: gesture(1180, [[125, face([21, 19.7, 34, 11.3], [79, 19.7, 34, 11.3])], [270, BROW_EYES], [405, BROW], [660, BROW], [840, mix(LOGO, BROW, .7)]]),
    plan: gesture(1280, [[120, WINCE], [260, GLAD_EYES.map(([x, y, ...rest]) => [x, y - 3.4, ...rest])], [370, GLAD_EYES], [510, SMILE], [790, SMILE], [1000, mix(LOGO, SMILE, .7)]]),
    error: gesture(1080, [[85, WINCE], [185, OOPS_LEFT], [305, OOPS], [610, OOPS], [800, mix(LOGO, OOPS, .65)]]),
    asleep: gesture(960, [[360, DROWSY], [960, ASLEEP]]),
    listening: gesture(260, [[260, LISTEN]]),
    hover: gesture(970, [[110, GLANCE], [235, GLANCE], [330, WINK_EYES], [465, WINK], [520, WINK], [635, WINKED], [710, WINKED], [880, LOGO]], WINK),
    done: { ms: 1500, still: LOGO, at: jump },
    surprise: { ms: 1370, still: GASP, at: gasp },
    talking: { ms: 4300, still: LOGO, at: chat },
  }
  /* Las que esperan se enseñan quietas tal y como se quedan */
  for (const name of ['permission', 'question', 'plan', 'error', 'asleep', 'listening']) FACES[name].still = FACES[name].at(FACES[name].ms)

  /* La boca al hablar. La forma que toca en cada momento la dice el núcleo, que oye lo que suena. */
  const MOUTHS = {
    rest: LOGO[2],
    closed: [63, 41.9, 32.9, 6.7, -3.4, 0, 0],
    small: [61.9, 44.2, 24.8, 12.4, -4.6, 0, 0],
    aa: [59.6, 46.5, 29.4, 26.1, -4.6, 0, 0],
    ee: [61.9, 44.2, 37.5, 12.4, -4.6, 2.3, 0],
    ii: [63, 43.1, 39.8, 9, -4.6, 2.3, 0],
    oo: [61.9, 45.4, 17.9, 25, 0, 0, 0],
  }

  /* ---------- Los dibujos ---------- */

  /* Un guion de un punto a otro. `bulge` es cuánto se abomba hacia la izquierda de su camino. */
  function line(x1, y1, x2, y2, thick, bulge = 0, round = 0) {
    const long = Math.hypot(x2 - x1, y2 - y1) || .001, angle = Math.atan2(y2 - y1, x2 - x1)
    return [(x1 + x2) / 2 - Math.sin(angle) * bulge / 2, (y1 + y2) / 2 + Math.cos(angle) * bulge / 2, long + thick, thick, angle * 180 / Math.PI, bulge, round]
  }
  /* Un arco de círculo que mira hacia arriba: su centro, su radio y cuántos grados abre a cada lado */
  function arc(x, y, r, open, thick) {
    const a = open * Math.PI / 180, side = r * Math.sin(a), high = r * Math.cos(a)
    return line(x - side, y - high, x + side, y - high, thick, high - r, 1 - 2 * Math.tan(a / 2) * Math.cos(a) / Math.sin(a))
  }
  const ring = (x, y, r, thick) => [line(x, y - r, x, y + r, thick, r, 1), line(x, y - r, x, y + r, thick, -r, 1)]
  const dot = (x, y, size) => [x, y, size, size]
  /* Mover y agrandar el dibujo entero alrededor de un punto */
  const place = (strokes, { dx = 0, dy = 0, size = 1, cx = 50, cy = 31 }) =>
    strokes.map(([x, y, w, h, r, b, k]) => [cx + dx + (x - cx) * size, cy + dy + (y - cy) * size, w * size, h * size, r, b * size, k])

  /* `still` es el momento en que mejor se entiende quieto. En el dibujo, `t` va de 0 a 1. */
  const drawing = (ms, still, draw) => { const at = t => pose(draw(unit(t / ms))); return { ms, at, still: at(ms * still) } }

  // De izquierda a derecha van el ojo izquierdo, la boca y el ojo derecho
  const ORDER = [0, 2, 1], ACROSS = [18, 82, 50]

  const DRAWINGS = {
    /* Una lupa que busca de un lado a otro */
    search: drawing(1800, .4, t => place([...ring(42, 24, 19.5, 10.5), line(60, 42, 78, 60, 13)], { dx: 9 * Math.sin(TURN * t), dy: 4 * Math.sin(TURN * t * 2) })),
    /* Un renglón se borra y el siguiente ocupa su sitio */
    edit: drawing(1450, .4, t => {
      const swap = between(t, 0, .45, .73, 1)
      return [[47 - 22 * swap, 10, 68 - 44 * swap, 12], [28 + 21 * swap, 31, 24 + 42 * swap, 12], [37, 52, 48, 11]]
    }),
    /* El signo de la consola, con el cursor detrás */
    command: drawing(1380, .1, t => [[31, 20, 40, 12, 39], [31, 39, 40, 12, -39], [73, 51, 29 - 16 * wave(t, .52, .21), 11]]),
    /* La wifi: las ondas vuelven al punto y salen otra vez, primero una y luego la otra */
    web: drawing(2300, .92, t => {
      const gone = soft((t - .16) / .16), one = 1 - gone + soft((t - .36) / .16), two = 1 - gone + soft((t - .5) / .18), near = 19.5 * one
      return [arc(50, 55, near, 48, 11), arc(50, 55, near + 19 * two, 48, 11), line(50, 54, 50.01, 54, 13.5 + 2.5 * between(t, .33, .39, .4, .52))]
    }),
    /* La flecha del ratón: llega, hace clic dos veces y se va */
    click: drawing(1800, .4, t => {
      const near = between(t, .02, .3, .74, .98), press = between(t, .36, .42, .43, .5) + between(t, .54, .6, .61, .68)
      const to = (long, angle) => [36 + long * Math.sin(angle * Math.PI / 180), 5 + long * Math.cos(angle * Math.PI / 180)]
      return place([line(36, 5, ...to(41, -1), 11), line(36, 5, ...to(41, 55), 11), line(...to(14, 27), ...to(62, 27), 13)], { dx: 15 - 13 * near, dy: 7 - 9 * near, size: 1 - .17 * press, cx: 36, cy: 5 })
    }),
    /* Tres renglones que se van escribiendo */
    other: drawing(1650, .4, t => [0, 1, 2].map(j => {
      const grow = wave(t, .235 + j * .245, .235), width = [44, 36, 28][j] + [30, 30, 38][j] * grow
      return [[11, 23, 11][j] + width / 2, 10 + 21 * j, width, 12 + 2 * grow]
    })),
    /* El segundo renglón crece y el cursor va delante */
    write: drawing(1550, .5, t => {
      const along = 40 * between(t, 0, .83, .9, 1)
      return [[47, 15, 68, 11], [44 + along, 43, 29, 9, 90], [21 + along / 2, 43, 15 + along, 11]]
    }),
    /* Tres puntos que saltan uno detrás de otro, como cuando alguien te está escribiendo */
    think: drawing(1560, .25, t => ORDER.map((j, k) => {
      const up = wave(t, .235 + .245 * j, .22), push = wave(t, .075 + .245 * j, .07) + wave(t, .397 + .245 * j, .065)
      return [ACROSS[k], 36 - 20 * up + 3 * push, 17 + 5 * push + 2 * up, 17 - 4 * push + 2 * up]
    })),
    /* Tres que salen del mismo sitio y vuelven, cada uno a su ritmo */
    team: drawing(1680, .45, t => [-150, -30, 90].map((angle, j) => {
      const u = angle * Math.PI / 180 + .22 * Math.sin(TURN * t), r = 15 + 16 * wave(t, .32 + .16 * j, .31)
      return dot(50 + r * Math.cos(u), 31 + r * Math.sin(u), 18)
    })),
    /* Tres renglones que se pliegan para ocupar menos */
    fold: drawing(1460, .6, t => {
      const tight = between(t, 0, .53, .76, 1)
      return [0, 1, 2].map(j => [50, 31 + (j - 1) * (26 - 14 * tight), 72 - 33 * tight, 12 - 4 * tight])
    }),
    /* Un candado que se cierra. El cuerpo son los dos ojos, uno encima del otro, y el aro es la boca. */
    lock: drawing(1000, .9, t => {
      const open = 10 * (1 - soft(t / .3)), knock = 2.4 * between(t, .24, .3, .31, .44)
      return [line(35, 38 + knock, 65, 38 + knock, 17), line(35, 51 + knock, 65, 51 + knock, 17), line(36, 27 - open + knock, 64, 27 - open + knock, 10.5, -21, 1)]
    }),
    /* El visto: primero el palo corto y luego el largo, que son un ojo y la boca */
    check: drawing(950, .9, t => {
      const first = soft(t / .16), then = soft((t - .12) / .3), x = 42 + 38 * then, y = 53 - 42 * then
      return place([line(22, 33, 22 + 20 * first, 33 + 20 * first, 13), line(42, 53, x, y, 13), line(42, 53, (42 + x) / 2, (53 + y) / 2, 13)], { size: 1 + .1 * between(t, .36, .48, .5, .68) })
    }),
    /* Una equis que dice que no con la cabeza */
    cross: drawing(850, 1, t => {
      const no = 9 * Math.sin(TURN * t * 2.5) * (1 - soft(t / .8))
      return [line(29 + no, 9, 71 + no, 53, 13), line(71 + no, 9, 29 + no, 53, 13), line(40 + no, 20.5, 60 + no, 41.5, 13)]
    }),
    /* Un reloj: la aguja va a saltos, como la de los segundos */
    clock: drawing(2000, .4, t => {
      const ticks = 8, n = Math.min(ticks, Math.floor(t * ticks)), a = (n + soft((t * ticks - n) / .35)) / ticks * TURN
      return [...ring(50, 31, 28, 10.5), line(50, 31, 50 + 15 * Math.sin(a), 31 - 15 * Math.cos(a), 9.5)]
    }),
  }

  /* ---------- De una pose a otra ---------- */

  const flat = s => (s[3] > s[2] ? [s[0], s[1], s[3], s[2], s[4] + 90, s[5], s[6]] : s)
  /* Con media vuelta un guion queda igual que estaba, así que siempre gira por el lado corto. Si apuntan casi al mismo
     sitio no gira: solo se estira. */
  function mixStroke(a, b, t) {
    if (Math.abs(a[4] - b[4]) >= 45) {
      a = flat(a)
      b = flat(b)
      const half = Math.round((a[4] - b[4]) / 180)
      b = [b[0], b[1], b[2], b[3], b[4] + half * 180, half % 2 ? -b[5] : b[5], b[6]]
    }
    return a.map((v, k) => v + (b[k] - v) * t)
  }
  /* `t` puede ser distinto para cada guion */
  const mixPose = (a, b, t) => a.map((s, j) => mixStroke(s, b[j], Array.isArray(t) ? t[j] : t))

  /* Lo que tarda la cara en hacerse dibujo y en volver. Los guiones salen de uno en uno, con la boca la última, y al volver
     se pasan un pelín de su sitio y se asientan. */
  const OUT = 360, BACK = 400
  const leaving = t => [0, 25, 55].map(wait => soft((t - wait) / 305))
  const coming = t => [0, 24, 49].map(wait => {
    const u = unit((t - wait) / 351)
    return soft(u * 1.26) + .035 * between(u, .54, .77, .77, 1)
  })

  /* ---------- Pintarla ---------- */

  const cut = n => Math.round(n * 100) / 100
  /* La forma y el grosor de un guion. Un círculo no pasa exacto por una curva así, pero a este tamaño no se nota. */
  function outline([x, y, w, h, r, b, k]) {
    const a = (r + (h > w ? 90 : 0)) * Math.PI / 180, half = Math.max(.001, Math.abs(w - h) / 2), c = Math.cos(a), s = Math.sin(a), pull = 2 / 3 * (1 - k) * half
    const at = (u, v) => cut(x + u * c - v * s) + ' ' + cut(y + u * s + v * c)
    return ['M' + at(-half, -b / 2) + 'C' + at(-half + pull, b * 5 / 6) + ' ' + at(half - pull, b * 5 / 6) + ' ' + at(half, -b / 2), String(cut(Math.max(4, Math.min(w, h))))]
  }
  function paint(paths, strokes) {
    strokes.forEach((stroke, j) => {
      const [shape, thick] = outline(stroke), path = paths[j]
      if (path.getAttribute('d') !== shape) path.setAttribute('d', shape)
      if (path.getAttribute('stroke-width') !== thick) path.setAttribute('stroke-width', thick)
    })
  }

  return { LOGO, FACES, DRAWINGS, MOUTHS, OUT, BACK, soft, mixStroke, mixPose, leaving, coming, outline, paint }
})()
