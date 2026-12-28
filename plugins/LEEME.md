# Plugins de Steerbar

[English](README.md) · **Español**

Steerbar trae lo justo: Claude, ChatGPT y la tarjeta desde la que se les dirige. Todo lo demás llega con plugins, y puede hacerlos cualquiera.

Un plugin es **una carpeta con un archivo `steerbar.json`**. Puede traer una de estas cosas, o varias:

| Trae | Para qué | ¿Abre un programa? |
| --- | --- | --- |
| **Un agente** | Otro icono en la barra, con sus conversaciones, su plan, sus permisos y sus mensajes | Sí |
| **Algo que escucha** | Enterarse de lo que hacen los demás agentes: apuntarlo, avisar en otro sitio, encender una luz | Sí |
| **Apariencias** | Los colores, la letra, los tamaños y los fondos de la tarjeta | No |

El programa puede estar hecho en lo que quieras. Para JavaScript, Python y Rust hay una pieza que se encarga de hablar con Steerbar.

## Qué hay en esta carpeta

| Carpeta | Qué es |
| --- | --- |
| `hermes`, `pi` | Los agentes que antes iban dentro de la app. Son programas en Rust |
| `apariencias` | Un estilo para cada agente. Hecho por Steerbar |
| `ejemplos/eco` | Un agente entero en 40 líneas de JavaScript. **Es la mejor plantilla para empezar** |
| `ejemplos/diario` | Uno que escucha, en Python: apunta en un archivo por día lo que terminan tus agentes |
| `ejemplos/papel-claro` | Una apariencia clara |
| `kit` | Las piezas para hablar con Steerbar: `steerbar.mjs`, `steerbar.py` y `rust` |

Para hacer una apariencia, ve directamente a [APARIENCIAS.md](APARIENCIAS.md).

## El primero, en dos minutos

1. Copia `ejemplos/eco` donde quieras y mete dentro `kit/steerbar.mjs`. También lo hace solo `node plugins/montar.mjs --ejemplos`, que los deja en `plugins/listos`.
2. En Steerbar, entra en **＋ › Plugins › Abrir la carpeta de los plugins** y copia ahí tu carpeta `eco`.
3. Vuelve a **Plugins**, pulsa **Eco** y luego **Encender**.
4. Eco ya está en la barra. Escríbele algo: te enseña un plan, te pide permiso y te contesta.

Ahora abre `eco.mjs` y cambia lo que hace. Cada vez que cambies algo, Steerbar te pedirá en **Plugins › Eco** que des por bueno el cambio: así nadie puede cambiarte un plugin sin que te enteres.

## `steerbar.json`

```json
{
  "api": 1,
  "id": "eco",
  "name": "Eco",
  "version": "1.0.0",
  "author": "Tu nombre",
  "description": "Qué hace, en una o dos frases.",
  "translations": { "en": { "description": "What it does, in one or two sentences." } },
  "homepage": "https://ejemplo.com",
  "run": ["node", "eco.mjs"],
  "agent": { "icon": "icono.svg", "color": "#7fe0c3", "can": ["write", "new", "ask"] },
  "listens": false,
  "skins": []
}
```

| Campo | Qué es |
| --- | --- |
| `api` | Siempre `1`. Obligatorio |
| `id` | Su nombre por dentro: de 2 a 32 letras minúsculas, números o guiones, y empieza por una letra. No valen `claude`, `chatgpt`, `codex`, `nueva`, `ventana` ni `steerbar`. Obligatorio |
| `name` | Cómo se llama. Obligatorio |
| `version`, `author`, `description`, `homepage` | Lo que se enseña antes de encenderlo. La página tiene que empezar por `https://` |
| `translations` | El `name` y la `description` en otros idiomas, por su código: `{ "en": { "name": "…", "description": "…" } }`. El panel de plugins usa los del idioma de Steerbar y, si falta alguno, los de arriba. En la barra, un agente se llama siempre como dice `name`. Hasta la 1.0.1, Steerbar usa siempre los de arriba |
| `run` | El programa y lo que se le pasa. Se busca primero en la carpeta del plugin y luego en el ordenador: `["node", "eco.mjs"]`, `["py", "-3", "diario.py"]` o `["mi-programa"]` |
| `agent.icon` | Una imagen svg, png, jpg o webp de hasta 128 KB. Un svg dibujado con `currentColor` sale del color del agente |
| `agent.color` | El color del agente. Tiene que verse sobre una tarjeta oscura |
| `agent.can` | Lo que se podrá hacer con él desde la tarjeta: `write`, escribirle; `new`, empezar conversaciones; `ask`, que pida permisos y pregunte. Sin nada, solo se mira |
| `listens` | `true` si quiere enterarse de lo que hacen los demás agentes |
| `skins` | Los archivos de sus apariencias |

Si algo está mal, Steerbar no lo abre y dice qué es en el panel de plugins.

## Un agente

### Contar una conversación

Di cómo está cuando cambie, o cada poco. Repetir lo mismo no cuesta nada: solo sale lo que ha cambiado.

```js
import { open } from './steerbar.mjs'

const app = await open()
app.session('1', { name: 'Arregla el inicio', project: 'mi-juego', status: 'busy' }, 'Voy a mirarlo.')
app.session('1', { status: 'idle' }, 'Ya está: faltaba una coma.')
app.bye('1')                 // se ha cerrado
```

```python
from steerbar import Steerbar

app = Steerbar()
app.session('1', {'name': 'Arregla el inicio', 'project': 'mi-juego', 'status': 'busy'}, 'Voy a mirarlo.')
app.session('1', {'status': 'idle'}, 'Ya está: faltaba una coma.')
app.run()                    # se queda escuchando
```

```rust
use serde_json::json;
use steerbar_kit::Steerbar;

let (mut app, news) = Steerbar::open();
app.session("1", json!({ "name": "Arregla el inicio", "status": "busy" }), "Voy a mirarlo.");
```

Lo primero es el nombre que tú le das a la conversación. Lo último es **lo que ha escrito tu agente, entero**: si crece, en la tarjeta crece; si es otro texto, se añade debajo. Admite Markdown.

**Todo es opcional, y lo que no digas se deduce.** Con decir que trabaja, lo que escribe y que ha terminado, la tarjeta ya enseña el tiempo, el ritmo, la respuesta final y el aviso de que ha acabado.

| Campo | Qué es |
| --- | --- |
| `name` | El título |
| `project`, `cwd` | En qué trabaja y en qué carpeta |
| `model` | El modelo |
| `status` | `idle`, quieta; `busy`, trabajando; `waiting`, te espera |
| `tasks` | El plan: `[{ id, subject, active, status }]`. `status` es `pending`, `in_progress` o `completed`. `active` es cómo se dice mientras lo hace («Leyendo el mapa») |
| `tools` | Lo que va haciendo: `[{ id, name, input, status }]`. `status` es `running`, `ok`, `error`, `denied` o `stopped`. La hora se apunta sola |
| `agents` | Sus ayudantes: `[{ id, name, type, status }]`. `status` es `running`, `completed`, `failed` o `stopped` |
| `context` | Lo llena que está su memoria: `{ percent, tokens, window }` |
| `pace` | Los tokens que lleva escritos: `{ tokens }` |
| `asking` | Lo que ha preguntado en su propia ventana, para leerlo aquí: `[{ question, options: [{ label }] }]` |
| `turn` | Solo si sabes cuándo empezó y acabó el encargo: `{ id, at, end, reason }`, con las horas en milisegundos. `reason` es `answer`, `aborted`, `error` o `refusal` |
| `final` | Solo si la respuesta final no es lo último que ha escrito: `{ text, at }` |

La tarjeta sabe contar estas herramientas en pocas palabras. Las demás salen con su nombre.

| Herramienta | `input` | Se lee |
| --- | --- | --- |
| `Bash`, `PowerShell` | `command`, `description` | La descripción o, si no hay, el comando |
| `Read`, `Write`, `Edit` | `file_path` | Leer mapa.png |
| `Grep`, `Glob` | `pattern` | Buscar setIcon |
| `WebSearch`, `WebFetch` | `query`, `url` | Buscar en internet: … |
| `Agent` | `description` | Subagente: … |
| `Paso` | `description` | Lo que tú digas, tal cual |

### Recibir mensajes

Con `"can": ["write"]` se le puede escribir, y con `"new"`, empezar conversaciones.

```js
app.on('message', async ({ session, text }) => {
  app.session(session, { status: 'busy' })
  const answer = await miAgente(text)
  app.session(session, { status: 'idle' }, answer)
})

app.on('new', ({ text }) => {
  const session = empezar(text)
  return session             // así la tarjeta sabe cuál es
})
```

El mensaje se da por entregado cuando tu función termina o al segundo y medio. Si antes falla, la tarjeta dice que no ha llegado y por qué: `throw new Error('Ahora mismo no hay conexión')`.

### Pedir permiso y preguntar

Con `"can": ["ask"]`. Tu programa espera a que la persona conteste.

```js
const answer = await app.ask('1', { tool: 'Bash', input: { command: 'npm test', description: 'Pasar las pruebas' } })
if (['once', 'session', 'always'].includes(answer?.action)) await ejecutar('npm test')
```

La respuesta trae `action`: `once`, `session` o `always` si te deja; `deny` si no, a veces con `text`; y `app` si prefiere contestar en tu agente. Si llega `null`, no se le ha podido enseñar o ya no hacía falta: **no lo hagas**.

El comando o el archivo se enseñan **enteros**, porque nadie debe aprobar algo sin verlo. Para enseñar un cambio, usa `Edit` con `file_path`, `old_string` y `new_string`, o `Write` con `file_path` y `content`.

También puedes hacer una pregunta o proponer un plan:

```js
await app.ask('1', { kind: 'question', input: { questions: [{ question: '¿Qué hago con el mapa?', options: [{ label: 'Rehacerlo' }, { label: 'Dejarlo' }] }] } })
// → { action: 'answer', answers: { '¿Qué hago con el mapa?': 'Rehacerlo' } }

await app.ask('1', { kind: 'plan', input: { plan: '## El plan\n1. Leer el mapa\n2. Mover el icono' } })
```

Si se resuelve en otra parte, dilo con `app.closed(id)`. El `id` es lo tercero que le pasas a `ask`. Si lo pones tú, no repitas uno que ya hayas usado.

### Capturas y uso de la cuenta

```js
app.image('1', fs.readFileSync('captura.png'), { tool: 'Captura' })
app.usage([{ kind: 'five_hour', percentUsed: 40, resetsAt: '2027-01-01T10:00:00Z' }])
```

Las capturas pueden ser png, jpg, gif o webp. `kind` puede ser `five_hour` o `seven_day`.

## Algo que escucha

Con `"listens": true`, a tu programa le llega lo que hacen los demás agentes.

```js
app.on('change', (session, changed) => {
  if (changed.status === 'waiting') avisar(session.name + ' te espera')
})
app.on('request', request => console.log('Pide permiso para', request.tool))
```

| Aviso | Qué te llega |
| --- | --- |
| `change` | La conversación entera y solo lo que ha cambiado |
| `gone` | Una conversación que ya no está |
| `request` | Un permiso o una pregunta que espera respuesta |
| `closed` | El mismo, ya resuelto, y dónde: `steerbar` (en la tarjeta) o `app` |

Una conversación trae lo mismo que cuenta un agente, y además `id`, `app` (de quién es), `online` y `text`. En `app.sessions` y `app.requests` tienes siempre cómo está todo.

**Escuchar no es mandar:** desde aquí no se puede contestar a un permiso ni escribir a un agente que no es el tuyo.

## En el idioma de la tarjeta

Lo que cuenta tu plugin se lee en la tarjeta, al lado de todo lo demás. `app.language` dice en qué idioma está: el que la persona ha elegido en **Opciones** o, si lo tiene en automático, el de Windows. El nombre y la descripción del plugin se traducen aparte, en `translations`, dentro de `steerbar.json`.

```js
const texts = { es: 'Nada pendiente', en: 'Nothing to do' }
const show = () => app.session('1', { name: texts[app.language] ?? texts.en })

show()
app.on('language', show)     // lo han cambiado: se cuenta otra vez
```

Es un código, como `es`, `en` o `pt-BR`. Hoy la tarjeta está en español y en inglés, pero llegarán más: decide en cuál hablas cuando no tengas el suyo.

**Cambiar de idioma no cierra tu plugin ni lo empieza de nuevo**: sigue con lo que estuviera haciendo. Te llega el aviso `language`, y `app.language` ya dice el nuevo. Lo que habías contado se queda como estaba hasta que lo cuentes otra vez.

En Python se llaman igual. En Rust es `app.language()`, y el cambio llega con las demás noticias, en `News::Heard`. Hasta la 1.0.1, Steerbar dice siempre `es`.

## Para que se porte bien

- **Guarda lo tuyo en `app.data`**, nunca en la carpeta del plugin. Si esa carpeta cambia, Steerbar pide a la persona que lo dé por bueno otra vez.
- **Termina cuando se cierre la entrada.** Las piezas ya lo hacen. A los tres segundos, Steerbar lo cierra.
- **No gastes si no pasa nada.** Mira los archivos que cambian, no todos cada segundo.
- **No escribas en la salida normal**: es por donde habláis. `console.log` y `print` ya van a tu registro.
- Hay topes para que un plugin no pueda estropear la tarjeta: 64 conversaciones, 120 líneas por segundo y 8 MB por línea. Su carpeta puede tener hasta 4000 archivos y 512 MB, su `steerbar.json` puede ocupar 128 KB, y ningún enlace puede llevar fuera de ella.

## Cuando algo no va

- **El panel de plugins** dice qué le pasa: qué falla en su ficha o con qué error se ha cerrado.
- **`~/.steerbar/plugins-datos/<id>/registro.txt`** guarda lo que imprime tu programa y sus errores.
- Si se cierra solo, Steerbar lo vuelve a abrir al cabo de 1, 5, 15 y 30 segundos. Después lo deja, y se puede abrir a mano.

## Seguridad

- Un plugin nuevo sale **apagado**. Antes de encenderlo se ve qué programa abre y qué podrá hacer.
- El programa de un plugin puede hacer en el ordenador lo mismo que quien lo enciende. **Steerbar no lo encierra**: por eso hay que fiarse de quien lo ha hecho.
- Lo que cuenta un plugin se comprueba, y nunca se pinta como código. No puede hacerse pasar por otro agente, ni aprobar permisos, ni ver la clave con la que se aprueban.
- Una apariencia son solo valores: no ejecuta nada, y no puede tapar un botón ni esconder un comando.

## Sin las piezas: qué se dicen

Steerbar abre el programa en la carpeta del plugin, sin ventana y con menos prioridad que lo que tengas en pantalla. Se hablan por la entrada y la salida normales, con **una línea de JSON por cada cosa**. Cada línea acaba en `\n` y en nada más: dentro de un texto puede haber otros saltos, como U+2028. Así se puede hacer un plugin en cualquier lenguaje.

Lo que dice tu programa:

| Línea | Qué significa |
| --- | --- |
| `{"type":"session","id":"1","set":{…},"said":"…"}` | Cómo está una conversación. En `set`, solo lo que ha cambiado |
| `{"type":"bye","id":"1"}` | Se ha cerrado |
| `{"type":"ask","session":"1","id":"p1","request":{…}}` | Pide permiso o pregunta. No repitas un `id` que ya hayas usado, ni aunque tu programa se vuelva a abrir |
| `{"type":"closed","id":"p1","by":"app"}` | Eso ya está resuelto. `by` es `steerbar` si le has hecho caso a lo contestado en la tarjeta |
| `{"type":"result","session":"1","id":"m1","status":"delivered"}` | Cómo ha acabado un mensaje: `queued`, `delivered` o `refused`, con `reason` |
| `{"type":"image","session":"1","id":"i1","mime":"image/png","tool":"…","data":"…"}` | Una captura, en base64 |
| `{"type":"usage","limits":[…]}` | Lo gastado de la cuenta |

Lo que le llega:

| Línea | Qué significa |
| --- | --- |
| `{"type":"hello","api":1,"version":"…","language":"es","data":"…"}` | La primera. `language` es el idioma de la tarjeta y `data`, la carpeta donde puede guardar lo suyo |
| `{"type":"language","language":"en"}` | Han cambiado el idioma de la tarjeta. El programa sigue abierto, y no se le saluda otra vez |
| `{"type":"message","session":"1","id":"m1","text":"…"}` | Le han escrito. Se contesta con `result` |
| `{"type":"new","id":"m2","text":"…"}` | Quieren empezar una conversación. Se contesta con `result` y el `session` que le hayas puesto |
| `{"type":"answer","session":"1","request":"p1","answer":{…}}` | La respuesta a lo que pidió. Se confirma con `closed` |
| `now`, `session`, `text`, `gone`, `request`, `closed` | Lo que hacen los demás, si escucha. `now` trae cómo está todo; el resto, cada novedad |

Con el tiempo pueden llegar líneas nuevas. **Las que no conozcas, sáltatelas.**

## Los que vienen con Steerbar

```
node plugins/montar.mjs              los compila y los deja en plugins/listos
node plugins/montar.mjs --instalar   y además los pone en el Steerbar de este ordenador
```

Las pruebas: `cargo test` en esta carpeta.
