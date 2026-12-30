# Steerbar plugins

**English** · [Español](https://steer.bar/hacer-un-plugin.html)

Steerbar comes with just the essentials: Claude, ChatGPT and the card you direct them from. Everything else comes as a plugin, and anyone can make one.

A plugin is **a folder with a `steerbar.json` file**. It can bring one of these things, or several:

| It brings | What for | Does it run a program? |
| --- | --- | --- |
| **An agent** | Another icon on the bar, with its conversations, its plan, its permission requests and its messages | Yes |
| **Something that listens** | Finding out what the other agents are doing: write it down, notify you somewhere else, turn on a light | Yes |
| **Themes** | The card’s colors, fonts, sizes and backgrounds | No |
| **A backdrop** | Paint behind the card: glass, a scene, anything you like. On Windows | Yes |
| **Pages** | Texts you read and write beside the card: notes, recipes, a script | Yes |

The program can be written in anything you like. For JavaScript, Python and Rust there’s a kit file that takes care of talking to Steerbar.

## What’s in this folder

| Folder | What it is |
| --- | --- |
| `hermes` | A Rust agent with a Python client for the local Hermes service |
| `notas` | Notes that are text files in your Documents folder. Also in Rust |
| `hyperglass-live` | A backdrop in Rust: glass that refracts whatever is on the screen, with the [RustyFiles](https://github.com/gelenmedya/rustyfiles) engine |
| `ejemplos/eco` | A complete agent in 40 lines of JavaScript. **It’s the best template to start from** |
| `ejemplos/diario` | One that listens, in Python: it keeps one file per day with what your agents finish |
| `ejemplos/papel-claro` | A light theme |
| `ejemplos/aurora` | A moving backdrop, in Python and with nothing to install. **The template for making your own** |
| `kit` | The files for talking to Steerbar: `steerbar.mjs`, `steerbar.py` and `rust` |

To make a theme, go straight to [THEMES.md](THEMES.md).

## Your first one, in two minutes

1. Copy `ejemplos/eco` wherever you like and put `kit/steerbar.mjs` inside. `node plugins/montar.mjs --ejemplos` does it for you too, and leaves the examples in `plugins/listos`.
2. In Steerbar, go to **Settings › Plugins › Add plugin › Open plugins folder** and copy your `eco` folder there.
3. Go back to **Plugins**, click **Eco** and then **Turn on**.
4. Eco is on the bar now. Write something to it: it shows you a plan, asks for your permission and answers. It speaks Spanish, so that’s a good first thing to change.

Now open `eco.mjs` and change what it does. Every time you change something, Steerbar will ask you to approve the change in **Plugins › Eco**: that way nobody can change one of your plugins without you finding out.

## `steerbar.json`

```json
{
  "api": 1,
  "id": "eco",
  "name": "Eco",
  "version": "1.0.0",
  "author": "Your name",
  "description": "What it does, in one or two sentences.",
  "translations": { "es": { "description": "Qué hace, en una o dos frases." } },
  "homepage": "https://example.com",
  "run": ["node", "eco.mjs"],
  "agent": { "icon": "icono.svg", "color": "#7fe0c3", "can": ["write", "new", "ask"] },
  "listens": false,
  "skins": []
}
```

| Field | What it is |
| --- | --- |
| `api` | Always `1`. Required |
| `id` | Its internal name: 2 to 32 lowercase letters, digits or hyphens, starting with a letter. You can’t use `claude`, `chatgpt`, `codex`, `nueva`, `ventana` or `steerbar`. Required |
| `name` | What it’s called. Required |
| `version`, `author`, `description`, `homepage` | What people see before they turn it on. The page has to start with `https://` |
| `translations` | The `name` and the `description` in other languages, by language code: `{ "es": { "name": "…", "description": "…" } }`. Settings uses the ones for the language Steerbar is in and, if one is missing, the ones above. On the bar, an agent always goes by its `name`. Up to version 1.0.1, Steerbar always uses the ones above |
| `run` | The program and its arguments. Steerbar looks for it in the plugin’s folder first, and then on the computer: `["node", "eco.mjs"]`, `["py", "-3", "diario.py"]` or `["my-program"]` |
| `agent.icon` | An svg, png, jpg or webp image of up to 128 KB. An svg drawn with `currentColor` takes the agent’s color |
| `agent.color` | The agent’s color. It has to be visible on a dark card |
| `agent.can` | What you’ll be able to do with it from the card: `write`, send it messages; `new`, start conversations; `ask`, have it ask for permission and ask questions. With none of them, it’s view only |
| `listens` | `true` if it wants to know what the other agents are doing |
| `skins` | The files of its themes |
| `backdrop` | `true` if it paints behind the card while one of its themes is on. Up to version 1.1.0, Steerbar only applies the theme |
| `pages` | The button for its pages on the bar: `{ "icon": "icono.svg", "color": "#ffd166" }`, like an agent’s. Up to version 1.2.0, Steerbar doesn’t know what it is |

If something is wrong, Steerbar doesn’t open the plugin and says what it is in **Settings › Plugins**.

## An agent

### Report a conversation

Say how it’s going whenever it changes, or every so often. Repeating the same thing costs nothing: only what has changed gets sent.

```js
import { open } from './steerbar.mjs'

const app = await open()
app.session('1', { name: 'Fix the home page', project: 'my-game', status: 'busy' }, 'Let me take a look.')
app.session('1', { status: 'idle' }, 'Done: a comma was missing.')
app.bye('1')                 // it has closed
```

```python
from steerbar import Steerbar

app = Steerbar()
app.session('1', {'name': 'Fix the home page', 'project': 'my-game', 'status': 'busy'}, 'Let me take a look.')
app.session('1', {'status': 'idle'}, 'Done: a comma was missing.')
app.run()                    # keeps listening
```

```rust
use serde_json::json;
use steerbar_kit::Steerbar;

let (mut app, news) = Steerbar::open();
app.session("1", json!({ "name": "Fix the home page", "status": "busy" }), "Let me take a look.");
```

The first argument is the ID you give the conversation. The last one is **everything your agent has written**: if it grows, it grows on the card; if it’s a different text, it’s added below. Markdown works.

**Everything is optional, and what you don’t say is worked out.** Say that it’s working, what it writes and that it has finished, and the card already shows the time, the speed, the final reply and the notice that it’s done.

| Field | What it is |
| --- | --- |
| `name` | The title |
| `project`, `cwd` | What it’s working on, and in which folder |
| `model` | The model |
| `status` | `idle`, not doing anything; `busy`, working; `waiting`, waiting for you |
| `tasks` | The plan: `[{ id, subject, active, status }]`. `status` is `pending`, `in_progress` or `completed`. `active` is how you say it while it’s happening (“Reading the map”) |
| `tools` | What it’s doing: `[{ id, name, input, status }]`. `status` is `running`, `ok`, `error`, `denied` or `stopped`. The time is recorded for you |
| `agents` | Its helpers: `[{ id, name, type, status }]`. `status` is `running`, `completed`, `failed` or `stopped` |
| `context` | How full its memory is: `{ percent, tokens, window }` |
| `pace` | The tokens it has written so far: `{ tokens }` |
| `asking` | What it has asked in its own window, so it can be read here: `[{ question, options: [{ label }] }]` |
| `turn` | Only if you know when the task started and ended: `{ id, at, end, reason }`, with the times in milliseconds. `reason` is `answer`, `aborted`, `error` or `refusal` |
| `final` | Only if the final reply isn’t the last thing it wrote: `{ text, at }` |

The card can describe these tools in a few words. The others appear under their own name.

| Tool | `input` | It reads |
| --- | --- | --- |
| `Bash`, `PowerShell` | `command`, `description` | The description or, if there isn’t one, the command |
| `Read`, `Write`, `Edit` | `file_path` | Read map.png |
| `Grep`, `Glob` | `pattern` | Search for setIcon |
| `WebSearch`, `WebFetch` | `query`, `url` | Search the web for … |
| `Agent` | `description` | Subagent · … |
| `Paso` | `description` | Whatever you say, word for word |

### Receive messages

With `"can": ["write"]` people can write to it, and with `"new"`, start conversations.

```js
app.on('message', async ({ session, text }) => {
  app.session(session, { status: 'busy' })
  const answer = await myAgent(text)
  app.session(session, { status: 'idle' }, answer)
})

app.on('new', ({ text }) => {
  const session = start(text)
  return session             // so the card knows which one it is
})
```

The message counts as delivered when your function finishes, or after a second and a half. If it fails before that, the card says it didn’t arrive and why: `throw new Error('No connection right now')`.

### Ask for permission and ask questions

With `"can": ["ask"]`. Your program waits for the person to answer.

```js
const answer = await app.ask('1', { tool: 'Bash', input: { command: 'npm test', description: 'Run the tests' } })
if (['once', 'session', 'always'].includes(answer?.action)) await run('npm test')
```

The answer comes with an `action`: `once`, `session` or `always` if you’re allowed to; `deny` if you aren’t, sometimes with a `text`; and `app` if they want to answer in your agent instead. If you get `null`, it couldn’t be shown or was no longer needed: **don’t do it**.

The command or the file is shown **in full**, because nobody should approve something without seeing it. To show a change, use `Edit` with `file_path`, `old_string` and `new_string`, or `Write` with `file_path` and `content`.

You can also ask a question or propose a plan:

```js
await app.ask('1', { kind: 'question', input: { questions: [{ question: 'What do I do with the map?', options: [{ label: 'Redo it' }, { label: 'Leave it' }] }] } })
// → { action: 'answer', answers: { 'What do I do with the map?': 'Redo it' } }

await app.ask('1', { kind: 'plan', input: { plan: '## The plan\n1. Read the map\n2. Move the icon' } })
```

If it gets settled somewhere else, say so with `app.closed(id)`. The `id` is the third argument of `ask`. If you set it yourself, don’t reuse one you’ve already used.

### Screenshots and account usage

```js
app.image('1', fs.readFileSync('screenshot.png'), { tool: 'Screenshot' })
app.usage([{ kind: 'five_hour', percentUsed: 40, resetsAt: '2027-01-01T10:00:00Z' }])
```

Screenshots can be png, jpg, gif or webp. `kind` can be `five_hour` or `seven_day`.

## Something that listens

With `"listens": true`, your program is told what the other agents are doing.

```js
app.on('change', (session, changed) => {
  if (changed.status === 'waiting') notify(session.name + ' is waiting for you')
})
app.on('request', request => console.log('Asking permission for', request.tool))
```

| Event | What you get |
| --- | --- |
| `change` | The whole conversation, and just what has changed |
| `gone` | A conversation that’s no longer there |
| `request` | A permission request or a question that’s waiting for an answer |
| `closed` | The same one, already settled, and where: `steerbar` (on the card) or `app` |

A conversation brings the same things an agent reports, plus `id`, `app` (whose it is), `online` and `text`. `app.sessions` and `app.requests` always hold the current state.

**Listening isn’t giving orders:** from here you can’t answer a permission request or write to an agent that isn’t yours.

## A backdrop

With `"backdrop": true`, your program paints whatever you like behind the card: glass, a video, a 3D scene. Steerbar has no graphics engine inside. It tells you where the card is, you put your window there, and the card turns see-through to show it. It only works on Windows.

The plugin also brings [a theme](THEMES.md), in `skins`: the one the card wears when the backdrop isn’t there. Its `veil` says how see-through the card gets.

The best template is [`ejemplos/aurora`](ejemplos/aurora): a complete backdrop in Python, using only what comes with Windows. Copy its folder, put `kit/steerbar.py` inside it and change `draw`.

### Find out where the card is

While the person has your theme on and your plugin is turned on, you get the `backdrop` event:

```python
@app.on('backdrop')
def backdrop(frame):
    if not frame['pieces']:
        remove()             # the card is hidden, or has another theme on
        return False
    return place(frame['hwnd'], frame['pieces'])
```

| Field | What it is |
| --- | --- |
| `hwnd`, `pid` | Steerbar’s window, and its process. Yours goes right behind it |
| `skin` | The `id` of the theme it has on |
| `captured` | `true` if the card shows up in screenshots right now. Your window has to do the same |
| `pieces` | The parts of the card you can see right now, front to back and 12 at most: `[{ part, x, y, width, height, radius, opacity }]` |

`part` is `card`, the card itself; `rail`, the bar with the agents; `panel`, the panel beside the card; `bar`, the bar at the bottom; or `tab`, a tab. Measurements are in screen pixels, from the corner of Steerbar’s window. `radius` is how round the corners are, and `opacity`, from 0 to 1, is how visible the part is while it appears or goes away.

When it’s still, the card talks to you twice a second; while something is moving, on every frame. If yours moves, paint it at your own pace and only use the event to know where.

In JavaScript it has the same name. In Rust it arrives in `News::Heard`, and you answer with `app.backdrop(true, captured)`.

### Say when it can be seen

**Return `true` only once yours can be seen.** The card stays see-through for as long as you say so. If you say no, if your program fails or if it goes two seconds without answering, the card goes back to its own color and can still be read. After five seconds without an answer, Steerbar closes it and opens it again.

### Stay out of the way

Your window is on the screen of someone who’s working or playing:

- **No focus, no clicks.** Give it `WS_EX_NOACTIVATE`, `WS_EX_TRANSPARENT` and `WS_EX_LAYERED`, and move it with `SWP_NOACTIVATE`. With `WS_EX_TOOLWINDOW` it stays off the taskbar.
- **Right behind the card.** Use `WS_EX_TOPMOST`, and pass the `hwnd` you get as the second argument of `SetWindowPos`.
- **In screenshots, do what the card does.** While `captured` is `false`, your window can’t appear in any: take it out with `SetWindowDisplayAffinity` and `WDA_EXCLUDEFROMCAPTURE` **before you answer**, because an agent may be about to look at the screen. When it’s `true`, put it back with `WDA_NONE`.
- **Don’t look at yourself.** If you look at the screen, keep your window and the card out of your picture. From Windows 11 24H2 on, `SetWindowExclusionList` does that, and they still show up in every other screenshot.
- **In real pixels.** Your program has to be `PER_MONITOR_AWARE_V2`, or Windows will change its measurements.
- **Stuck to it.** Dragging the card moves its window, and the measurements don’t change: check where it is with `ClientToScreen`, or have `SetWinEventHook` tell you.
- **Never left behind.** Remove everything if `pieces` arrives empty, if the input closes or if three seconds go by with no news. The JavaScript and Python kits already tell you about that last one, with an empty `backdrop`.
- **Idle when it can’t be seen.** While the card is hidden, don’t paint or look at the screen.

## Pages

With `pages`, your plugin has texts that people read and write from Steerbar. The card shows the list and, when you click one, it opens beside the card in a window of its own, with an editor that’s already made: headings, lists, checkboxes, links, code and pictures. **All you do is say which ones there are and save what you get.**

This is a complete plugin, with one file per page. Its `steerbar.json` has `"pages": {}`:

```js
import fs from 'node:fs'
import path from 'node:path'
import { open } from './steerbar.mjs'

const app = await open(), at = id => path.join(app.data, id)
const ids = () => fs.readdirSync(app.data).filter(id => id.endsWith('.md'))
const read = id => {
  const text = fs.readFileSync(at(id), 'utf8')
  return { id, title: text.split('\n')[0].replace(/^#+ /, ''), text, version: String(fs.statSync(at(id)).mtimeMs) }
}
const show = () => app.pages(ids().map(id => ({ ...read(id), text: undefined })), { new: 'New recipe', folder: app.data })

app.on('page', ({ do: what, page, text }) => {
  const id = page || Date.now() + '.md'
  if (page && !ids().includes(page)) throw new Error('That one is gone')
  if (what === 'save') fs.writeFileSync(at(id), text)
  if (what === 'delete') fs.rmSync(at(id))
  show()
  if (what === 'open' || what === 'save') return { page: read(id) }
})
show()
```

The real one, pictures included, is [`notas`](notas).

### Say which ones there are

You give `app.pages` the list, in the order it should appear. Repeating the same one costs nothing.

| Field | What it is |
| --- | --- |
| `id` | Its internal name. Required |
| `title`, `note` | The title and, below it, its first words |
| `at` | When it changed, in milliseconds |
| `version` | Something that changes whenever its text does: a date, a hash. If it changes while the page is open, Steerbar asks for it again |

Next to the list go `new`, the label of the button that starts another one, and `folder`, the folder they’re in, if they’re files, so that people can open it. Without them, those buttons don’t appear.

### Do what you’re asked

What needs doing with a page arrives at `page`, one thing at a time:

| `do` | What you get | What you return |
| --- | --- | --- |
| `open` | `page`, its `id` | `{ page: { id, title, text, version, at } }` |
| `save` | `page`, `text` and `version` | The same, and you can leave out `text`. If `page` is empty, it’s a new one |
| `close` | `page` | Nothing: nobody is writing in it anymore |
| `delete` | `page` | Nothing. The person has already been asked |
| `attach` | `mime` and `data`, a picture in base64 | `{ src }`: what the text should call it |
| `picture` | `src`, one of the pictures the text mentions | `{ mime, data }`, with its bytes |

- **The text is Markdown.** Steerbar saves it on its own, a moment after each pause, and doesn’t change the lines nobody touches.
- **Don’t overwrite what someone else wrote.** In `save`, `version` is the last one you gave. If yours is a different one by now, save what you get separately, return the `id` of that copy and explain it in `notice`, next to `page`.
- **The `id` can change when you save.** For example, so that the file is named after the title. Steerbar carries on with the one you return.
- **If something fails, throw an error.** The person reads its message, and what they’ve written isn’t lost: Steerbar tries again.
- **Don’t trust `src`.** It comes from the text, and a text can be brought in from anywhere. Only hand over pictures from your own folder, never a network address.
- A text can take up 2 MB, and a picture, 5 MB. Pictures are png, jpg, gif or webp. Answer within 15 seconds.

In Python they have the same names: `app.pages(pages, new='…', folder='…')` and `@app.on('page')`, which gets a dictionary and returns another. In Rust they’re `app.pages(new, folder, pages)` and, to answer what arrives in `News::Heard`, `app.page(&news["ask"], Ok(json!({ … })))`.

## In the card’s language

What your plugin reports is read on the card, next to everything else. `app.language` tells you which language the card is in: the one the person has chosen in **Settings** or, if it’s set to automatic, the one Windows uses. The plugin’s own name and description are translated separately, in `translations`, inside `steerbar.json`.

```js
const texts = { en: 'Nothing to do', es: 'Nada pendiente' }
const show = () => app.session('1', { name: texts[app.language] ?? texts.en })

show()
app.on('language', show)     // it has changed: report it again
```

It’s a code, such as `es`, `en` or `pt-BR`. Today the card comes in Spanish and English, but more will come: decide which one you use when you don’t have theirs.

**Changing the language doesn’t close your plugin or start it over**: it carries on with whatever it was doing. You get the `language` event, and `app.language` already has the new one. What you had reported stays as it was until you report it again.

In Python they have the same names. In Rust it’s `app.language()`, and the change arrives with the rest of the news, in `News::Heard`. Up to version 1.0.1, Steerbar always says `es`.

## Good manners

- **Keep your own things in `app.data`**, never in the plugin’s folder. If that folder changes, Steerbar asks the person to approve it again.
- **Finish when the input closes.** The kit files already do. After three seconds, Steerbar closes your program.
- **Don’t keep the computer busy when nothing is happening.** Look at the files that change, not at all of them every second.
- **Don’t write to standard output**: that’s where you talk to each other. `console.log` and `print` already go to your log.
- There are limits so that a plugin can’t ruin the card: 64 conversations, 120 lines per second and 8 MB per line. Its folder can have up to 4000 files and 512 MB, its `steerbar.json` can take up 128 KB, and no link can lead outside the folder.

## When something doesn’t work

- **Settings › Plugins** says what’s wrong: what fails in its `steerbar.json`, or the error it closed with.
- **`~/.steerbar/plugins-datos/<id>/registro.txt`** keeps what your program prints and its errors.
- If it closes on its own, Steerbar opens it again after 1, 5, 15 and 30 seconds. After that it stops trying, and it can be reopened by hand.

## Security

- A new plugin starts **off**. Before you turn it on, you see which program it runs and what it’ll be able to do.
- A plugin’s program can do anything on the computer that the person who turns it on can do. **Steerbar doesn’t sandbox it**: that’s why you need to trust whoever made it.
- What a plugin reports is checked, and never treated as code. It can’t pass itself off as another agent, approve permission requests or see the key they’re approved with.
- A theme is only values: it doesn’t run anything, and it can’t cover a button or hide a command.

## Without the kit: what they say to each other

Steerbar opens the program in the plugin’s folder, with no window and with lower priority than whatever you have on screen. They talk through standard input and output, with **one line of JSON for each thing**. Each line ends in `\n` and nothing else: inside a text there can be other line breaks, such as U+2028. That way you can make a plugin in any language.

What your program says:

| Line | What it means |
| --- | --- |
| `{"type":"session","id":"1","set":{…},"said":"…"}` | How a conversation is going. In `set`, only what has changed |
| `{"type":"bye","id":"1"}` | It has closed |
| `{"type":"ask","session":"1","id":"p1","request":{…}}` | It asks for permission or asks a question. Don’t reuse an `id` you’ve already used, not even if your program is opened again |
| `{"type":"closed","id":"p1","by":"app"}` | That’s already settled. `by` is `steerbar` if you’ve acted on the answer from the card |
| `{"type":"result","session":"1","id":"m1","status":"delivered"}` | What happened to a message: `queued`, `delivered` or `refused`, with a `reason` |
| `{"type":"image","session":"1","id":"i1","mime":"image/png","tool":"…","data":"…"}` | A screenshot, in base64 |
| `{"type":"usage","limits":[…]}` | How much of the account has been used |
| `{"type":"backdrop","ready":true,"captured":true}` | Whether what you paint behind the card can be seen yet, and whether it shows up in screenshots. One for each `backdrop` you get. If you can’t paint while the card shows up in screenshots, say no to both: the card explains it |
| `{"type":"pages","new":"…","folder":"…","pages":[{"id":"…","title":"…","note":"…","at":0,"version":"…"}]}` | The pages it has, all of them every time something changes |
| `{"type":"page","ask":1,"page":{…}}` | What it was asked about one of them, with the same `ask`. Always answer, even if there’s nothing to say: `{"type":"page","ask":1}`. If it couldn’t be done, `error` |

What Steerbar says to it:

| Line | What it means |
| --- | --- |
| `{"type":"hello","api":1,"version":"…","language":"en","data":"…"}` | The first line. `language` is the language the card is in, and `data` is the folder where it can keep its own things |
| `{"type":"language","language":"es"}` | Someone has changed the card’s language. The program stays open, and it isn’t greeted again |
| `{"type":"message","session":"1","id":"m1","text":"…"}` | Someone has written to it. It answers with `result` |
| `{"type":"new","id":"m2","text":"…"}` | Someone wants to start a conversation. It answers with `result` and the `session` you’ve given it |
| `{"type":"answer","session":"1","request":"p1","answer":{…}}` | The answer to what it asked for. It confirms with `closed` |
| `now`, `session`, `text`, `gone`, `request`, `closed` | What the others are doing, if it listens. `now` brings the current state; the others, each change |
| `{"type":"backdrop","hwnd":1,"pid":1,"skin":"…","captured":true,"pieces":[…]}` | Where the card is, if it paints behind it. With `hwnd` at zero and no `pieces`, it has to remove everything |
| `{"type":"page","ask":1,"do":"save","page":"…","text":"…","version":"…"}` | What to do with a page, if it has any. It answers with `page` |

New kinds of lines may arrive over time. **Skip the ones you don’t know.**

## The ones that come with Steerbar

```
node plugins/montar.mjs              builds them and leaves them in plugins/listos
node plugins/montar.mjs --instalar   and also puts them in the Steerbar on this computer
```

**Add plugin** and **Check for updates** in **Settings › Plugins** use Steerbar’s signed catalog. Each entry specifies the plugin version, required API and download hash. For updates, keep the same `id`, increase the three-part version in `steerbar.json` and store user data outside the program folder in `data`. Third-party plugins can still be installed manually.

The tests: `cargo test` in this folder.
