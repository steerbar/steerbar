# Steerbar

**English** · [Español](https://steer.bar/instalar.html)

A floating window for Windows 11 that shows what Claude and ChatGPT are doing in real time, and lets you message them, answer their permission requests and reply to their questions without leaving what you’re doing.

It comes with just the essentials. Other agents, themes and more are added with [plugins](plugins/README.md), and anyone can make them.

## Get it running

1. Download [Steerbar-instalador.exe](https://github.com/steerbar/steerbar/releases/latest/download/Steerbar-instalador.exe) and open it. It installs just for you and doesn’t ask for administrator rights. Windows will warn you that it doesn’t recognize the app, because code signing costs money and Steerbar doesn’t have it yet: click **More info** and then **Run anyway**.
2. The first time you open it, **Getting started** asks what you work with, how the card should look and how you’ll use it. Steerbar reads nothing until you turn an agent on. You can skip these steps, and go back to them whenever you like from **Settings › General**. After that, Steerbar collapses into a floating face. Click it to open it; if you follow more than one agent, hover over it to choose which.
3. Turn on **Claude**. This copies a plugin to `.claude\skills\steerbar`, inside your user folder. Nothing else changes.
4. Start a new conversation in Claude’s **Code** tab. It’ll appear in Steerbar on its own. For conversations that were already open, you’ll see what they’re doing and their plan while you have them in the Claude window. To answer their permission requests here too, quit Claude completely, from its icon next to the clock, and open it again. You only need to do this once: when Steerbar updates, they keep going as if nothing had happened.
5. **In a terminal**, without the app, open `claude` as usual and it’ll appear on its own. If it was already open, you’ll see its name, what it’s doing and its last reply; to message it and answer its permission requests here, type `/reload-plugins` in it: there’s no need to close it. If it still doesn’t connect, close it and open it again with `claude --continue`.
6. Regular **ChatGPT** chats, such as Instant, and regular **Claude** chats appear in their tab when you open their window. Codex conversations running on your computer appear on their own. To see any of them, turn on **ChatGPT**. To answer Codex permission requests here, go to **Settings › Agents › ChatGPT** and turn on **Answer its permission requests**. Next, open **Hooks** in ChatGPT’s settings and approve the Steerbar hook: until then, ChatGPT will ask you itself.

## Using it

### Watch

- **Always in view.** What the agent is doing now and how long it has taken, the plan with its steps, the conversation’s title and your 5-hour usage, or the weekly one if that’s the one about to run out. When Claude Code or Codex works with subagents, a box above the plan says how many there are and how long they’ve been going, with a dot for each one: filled if it has finished, empty if it’s still working and red if it has failed. Click it to open **Subagents**.
- **Messages in progress and screenshots.** They make the card bigger for a while. Keep the mouse over it to read them before it shrinks back. The **Screenshots** button brings the pictures back, even after you close Steerbar and open it again.
- **A bigger look at a screenshot.** Click it and it opens next to the card, in a window of its own, without taking your focus. Zoom in with the mouse wheel or a double-click, and go to the others with the arrows on the sides. Move the window by its top bar and stretch it by its edges.
- **When it finishes**, the result opens in a panel, along with the last things the agent did, and stays there until you close it. You can copy it, or open the conversation in its app or its terminal. If it’s long, keep reading with the mouse wheel or click **View full reply**. To reply, use the text box; if the card is collapsed or the result is from another conversation, click the result’s title first. If several finish, the top of the panel says how many more there are: click that to go to the next one. Errors appear the same way, in red. If you have a draft or a pending permission request, the result waits.
- **Read aloud.** With **Settings › Voice › Read aloud** turned on, you hear what the agent says as it works and, when it finishes, its reply, without any code they have inside. The first time, you need to download the voice: about 160 MB, from Hugging Face. It speaks 13 languages, and if a text is in a different one from the voice you chose, a voice in that language reads it. You only hear the conversation you see on the card and, while it talks, the face moves its mouth. To silence it, use the button that appears on the bar: it says nothing more until the reply. Closing the reply stops it too, and its speaker lets you hear it again. Rest the mouse on either of those two buttons for a moment and the volume appears.
- **The icons on the bar.** These are the agents: Claude, ChatGPT and the ones your plugins add. Click one to see its conversations; click it again to open the list. Double-clicking tries to bring its app to the front, or the terminal it’s in. Each one has its own color, which you can see before you open it.
- **Tabs.** These are the open conversations, plus any you open from the list, even if they’ve already closed. The ones you open, and new ones you haven’t started yet, stay until you close them or close Steerbar. Double-click a tab to open its conversation in its app or its terminal; with ChatGPT and Codex, it only brings up the app. Until you choose one, the card goes to whichever is working. If another one needs you, the card switches to it; if you go back to yours, it leaves the other for later. Each tab keeps what you were writing, and the one for regular ChatGPT chats has a lightning bolt. Tabs have the same names as in Claude and, until a conversation has a name, they show your first message. If the name doesn’t fit, the tab keeps the words that say the most: the full one is on the card and appears when you hover. The ones a program starts with `claude -p` don’t have a tab unless you open it: they’re in the list, and they appear if they ask you for something.
- **Marks.** They tell you what’s happening where you aren’t looking: coral means it’s working, yellow means it’s waiting for you and green means it has finished and you haven’t seen it yet. The face and its colored dot say the same at a glance.
- **The face.** It shows what the agent is doing. Its eyes read, think or work, and every so often its three strokes turn into a drawing: a magnifying glass when it searches, a line that changes when it edits a file, a prompt when it runs a command, Wi-Fi when it opens a web page, an arrow when it uses the mouse, three dots when it thinks. For a permission it closes a padlock, for a question it raises an eyebrow, and it stays that way until you answer. When it finishes it draws a check mark, and if it completed the whole plan, it smiles. If nothing happens for five minutes, it falls asleep.
- **All conversations.** Click **＋**, the card’s title, or the arrow that appears when there are more than five. The list has the open ones, lets you start a new one, and keeps the closed ones for 12 hours. Every open conversation has its tab, except those started by a program, which only appear in the list. With **Automatic** on, the card goes on its own to the one that needs you or the one that’s working. Choosing one yourself turns it off, and the card stays there unless another one needs you.
- **The context ring.** It opens **Performance**: the speed, the context, the limits and **Session stats**, the scoreboard for the whole conversation (time worked, actions, tokens, best streak without a failure, files, permissions and subagents). In Claude Code, it also has the estimated cost, at API prices: on a subscription, it isn’t what you pay. Hover over the ring to see **Subagents** and **Full reply**.

### Answer

- **Permission requests and questions.** Answer with the buttons, or write to deny a request and say what to do instead. You can also answer in the app; Steerbar notices and clears the request. **Always** saves a rule for that project: the rule is shown underneath, and you have to hold the button for it to count.
- **You see everything before you allow it.** The whole command or file, including any invisible characters, marked with their code, like `‹U+202E›`. In a plan, you also see the text’s formatting marks, such as asterisks, and where each link goes. Anything too long to show in full can only be answered in its own app.
- **If a subagent asks**, an amber tab appears with a shield and the number of requests. Open it and choose which one to answer. Each one keeps its own draft, and you can keep writing in the chat in the meantime.

### Write

- **A message.** Hover over the card, click the text box, write and press Enter. When you send it, the focus goes back to what you were using. Escape takes you back too.
- **A new conversation.** Click **＋**, choose **New Claude session** or **New ChatGPT chat** and write the first message. It opens in the app’s window, which has to be open, and stays in the background. Claude uses the folder selected there. If its app isn’t open and you have Claude Code, it starts in a new terminal, in the folder of the last open session you wrote in or, if there isn’t one, in your user folder.
- **Dictation.** The first time, the microphone asks what language you speak and offers to download it: about 35 MB, from GitHub. There are more than 70 languages, and some come together: the same file works for Spanish, English, Italian and Portuguese. Right-click the microphone to change the language, or to get the 522 MB model, which is more accurate and detects 25 languages on its own. After that:
  - **Hold Ctrl and the key to the left of 1** (the backtick, on a US keyboard) and talk, even while you’re in a game. Release it to finish, and tap it to send the message.
  - **Tap it with nothing written**, or click the microphone, to go hands-free. It stops on its own when you stop talking.
  - You can also dictate the answer to a question, or deny a permission request and say what to do instead.
- **Capture part of the screen.** Right-click the **Screenshots** button and drag. It’s copied when you let go; Escape or the right button cancels. From the thumbnail you can open Claude or ChatGPT, choose the conversation and paste with Ctrl + V.

### Settings

Everything you can change is in one place. Open it with the sliders button on the bar, by right-clicking the face, or from the icon next to the clock.

- **Agents.** Turn on the ones you want to follow. When you turn one off, Steerbar stops reading its conversations, removes what it added to it and hides its icon. Click its name to see what you can do with it from here, because it isn’t the same for all of them: see what it’s doing, send it messages, start conversations, answer its permission requests and see its plan. What’s optional has a switch.
- **Plugins.** Add, turn on, turn off and remove them.
- **Look.** The theme, the short titles on the tabs and the size.
- **Voice.** Dictation and reading aloud, each with its own switch. Turning one off hides its button, and frees the dictation key. Click its name to see its options: for dictation, the language, which right-clicking the microphone also opens; for reading, which voice it is, how loud, whether it reads what the agent says along the way (**Read while it works**), whether it reads the reply (**Read when finished**) and whether it has the **Core effect**, which makes it sound like a machine that’s almost singing. The effect is off by default.
- **General.** The language, your screenshots, moving it with Shift + right-click, updates and the first steps.

### Arrange it your way

- **Move it.** Drag any part of the card. The bar and the text box tuck in while it moves, and come back when you let go. If you put it in the bottom half of the screen, it grows upwards. Double-click an empty strip on one side to send it to the other side of the monitor; the top or bottom strip moves it up or down.
- **Move it from anywhere.** Hold Shift and drag with the right button, even over another app or on another screen. Let go slowly to place it precisely, or give it a push so it glides and slows down on its own. This shortcut takes over Shift + right-click even if you don’t drag. To free it, turn off **Move with Shift + right-click** in **Settings › General**.
- **Keep it still.** The pin, at the top right, fixes the card where it is, and it’ll still be there the next time you open it. While it’s pinned, dragging doesn’t move or resize it. Click the pin again to release it.
- **Size.** Drag a corner to adjust the width, between 294 and 400 pixels, or choose one of the three sizes in **Settings › Look**.
- **Put it away.** To collapse the card into the face, click the **×** on the bar or the face itself. Click the face again and it opens on the last agent you used. The **×** on a panel closes the panel. The one on a tab, or a middle click, hides the tab without closing the conversation: to get it back, choose it in the **＋** list. If you’ve closed them all, turn on **Automatic** in that list and they come back. Pending permission requests still show up.
- **Tabs, your way.** Right-click one to rename it or to open another conversation in a new tab. Right-click an agent’s icon to go to **Settings › Agents**.
- **Light or dark.** Under **Settings › Look**. Plugins can bring more. Animations stay still if Windows is set to reduce motion.
- **Language.** In **Getting started** or **Settings › General**, choose **Automatic**, **Español** or **English**. Automatic uses the first of your Windows languages that has a translation. If none of them does, it uses English. Your choice is saved on this computer and applies right away.
- **Your own screenshots.** Steerbar doesn’t appear in any. If you want it in yours, turn on **Include Steerbar in my screenshots** in **Settings › General**. It never appears in the ones an agent takes.
- **Quit.** Right-click the icon next to the clock and choose **Quit**.

## Plugins and themes

**Settings › Plugins** shows the ones you have. To add one of Steerbar’s, click **Add plugin** and then **Add** next to its name. For one made by someone else, click **Open plugins folder** in that same place, copy its folder there and it’ll appear in the list. To remove one, click its name and then **Remove this plugin**: its folder and what it saved go to the Recycle Bin.

- **A new one starts turned off.** Before you turn it on, you see which program it runs and what you’ll be able to do with it. A plugin can do anything on your computer that you can: only turn it on if you trust whoever made it.
- **If its folder changes**, Steerbar asks you to approve it again. It looks at what’s inside each file, not just its date, and checks every time it opens the plugin.
- **A plugin can’t approve permission requests or send messages** to Claude or ChatGPT. If it brings an agent, you can write to that agent and answer it from the card, if it allows that. If it listens to the others, that’s made clear before you turn it on.
- **Themes** are chosen under **Settings › Look**. They only change colors, fonts, sizes and backgrounds: they don’t run anything.

In **Settings › Plugins**, click **Check for updates**. If a new version appears, open the plugin and click **Update**. The plugin keeps its saved data. If it runs a program, review it and turn it back on. Steerbar only offers this option for unmodified official versions.

**Add plugin** checks the signed catalog on GitHub. Steerbar verifies each download and saves the last valid catalog. Compatible plugins can ship between app releases. The [ZIP from the latest Steerbar release](https://github.com/steerbar/steerbar/releases/latest/download/Steerbar-plugins.zip) is still available for manual installation and may contain older versions.

| Plugin | What it does |
| --- | --- |
| **Hermes** | Follows all profiles. In local chats you can send messages, start conversations, answer questions and review permissions |
| **Notes** | Notes with lists, checklists, links and screenshots. Each one is a file of yours |
| **HyperGlass Live** | Turns the card into glass: it refracts whatever is behind it in real time. It’s the glass from [RustyFiles](https://github.com/gelenmedya/rustyfiles) |

To get the glass, turn on **HyperGlass Live** and choose **Smoke** or **Ice** under **Settings › Look**. Smoke is dark, and gets darker if there’s something light behind it; Ice is light. Permission requests and questions always show on their own color, so they’re easy to read. The plugin looks at your screen to refract it, but it doesn’t save or send anything, and it stops looking when you hide the card, change themes or turn it off. It shows up in your screenshots whenever the card does. That takes Windows 11 24H2 or later: on anything older, there’s no glass while **General › Include Steerbar in my screenshots** is on, because it would reflect itself.

With **Hermes** running, choose a tab and press **Enter** to send. If Hermes is working, your message guides the current turn. To queue a separate turn, type `/queue` followed by your message. **＋ › New Hermes conversation** starts in your main profile, in your home folder. Use the buttons, type or dictate a reply. If Hermes doesn't confirm delivery, check the chat before sending again.

Want to make one? The [guide](plugins/README.md) starts with a complete agent in 40 lines, and the one for [themes](plugins/THEMES.md), with two files.

### Notes

Turn on the **Notes** plugin and its icon appears on the bar. Click it to see your notes, open one or start another. You write them in a window next to the card, the same one that gives you a bigger look at screenshots, and they save themselves.

- **Writing.** The first line is the title. At the bottom are the buttons for headings, lists, checklists, bold and the rest. If you’d rather keep your hands on the keyboard, start the line with `#`, `-`, `1.` or `[]` and a space.
- **Links.** Paste an address and it just works. Paste it over some selected words and they become the link. Click a link to open or change it, or hold Ctrl to open it right away.
- **Images and screenshots.** Paste them, drop them in, or capture part of the screen from the note itself. And when you’re taking a bigger look at an agent’s screenshot, the page icon at the top sends it to the note you choose.
- **Each note is a text file** (`.md`) named after its title, in the **Steerbar notes** folder inside your Documents. Its images go next to it, in `images`. You can open them with other programs, and what you change there shows up here. If a note changes in both places at once, both versions are kept.
- **In another folder.** Write its path in a file called `carpeta.txt`, inside `.steerbar\plugins-datos\notas`.
- **When you delete one**, it goes to the Recycle Bin, and its images stay in the folder. If you remove the plugin, your notes stay where they were.

## With ChatGPT

- Codex conversations running on your computer appear on their own. The ones running in the cloud don’t record anything here, even if they use your files: you see the one that’s open in its window, with what it’s doing at each moment, what it says and how long it takes. You don’t see its permission requests, its plan or its subagents.
- For regular chats, you see the conversation that’s open in its window. If you’ve just opened it minimized, nothing shows until you’ve looked at it once.
- It reads your message at the end of the turn, not halfway through. If it was idle, that takes a few seconds; in Codex, up to 10. Steerbar tells you when it has been read and, if it doesn’t get there, puts it back in the text box.
- If you’ve stopped Codex, it won’t read messages until you write to it in its own window.
- Codex permission requests are allowed or denied one at a time: there’s no **Always**. If you have ChatGPT in front of you, or click **Answer in ChatGPT**, it asks you itself. The same goes while it’s controlling the mouse or the keyboard, so that it can’t click your answer itself.
- If Codex reports that a command will run outside the conversation’s folder, the request shows where it will run. Hover over the folder name to see the full path. Some versions of Codex don’t report this change of folder.
- If you’ve set ChatGPT to review permission requests on its own, Steerbar stays out of it. Those reviews appear grouped under **Subagents**.
- Some questions keep it waiting until you answer in its window. Steerbar shows them in full, but you can’t answer those from here.
- It doesn’t write down its plan unless you turn that on. In **Settings › Agents › ChatGPT**, turn on **See its plan**: Steerbar changes only that ChatGPT setting, and it applies to the conversations you start from then on.

## With Claude projects and cloud sessions

- They don’t run on your computer, so Steerbar reads them from the Claude window. You see the one you have open, even if the window is covered.
- You see the title, the plan, what it’s doing at each moment, its messages and how long it has been going since Steerbar first saw it. You don’t see subagents or screenshots.
- You can write to them while they work, too. If they ask for permission, you answer in Claude.

## How it works

- **Everything stays on your computer.** It doesn’t use any AI API. The only tokens spent are the ones for the messages you send.
- **Claude Code:** a plugin inside it sends what happens in each session to Steerbar, through `127.0.0.1`. First, it checks that Steerbar is the one listening. And on Windows, only Claude Code itself can speak for a session it has listed as open. Steerbar finds out which terminals there are in `.claude\sessions`, where Claude Code lists them. It reads the conversations, in `.claude\projects`, to follow the ones that aren’t connected, to work out **Session stats** and to get the screenshots back when you reopen it, because it doesn’t save them to disk.
- **Regular chats** in ChatGPT and Claude don’t store anything on the computer. Steerbar reads their window the way a screen reader would, and writes in their text box and presses send the same way. It doesn’t bring the window to the front or take your focus. Claude projects and cloud sessions, and Codex in the cloud, work the same.
- **Codex on your computer:** it reads the files where Codex keeps each conversation, in `.codex`. Your messages go into its queue, the same one its terminal program uses. If a new version changes that queue, Steerbar writes nothing and tells you.
- **Plugins** are separate programs, tied to Steerbar: if it closes, they close. They talk to it through standard input and output, with no ports or keys.
- **Only the Steerbar window approves permission requests.** Its key lives in memory. The one for the Claude plugin, which is on disk, can’t do that. Nor can it change a request you’re already looking at.
- It doesn’t take pictures of the screen or change anything in the apps. While an agent is looking at your screen or moving the mouse, Steerbar isn’t in its screenshot, its clicks go right through and what it types doesn’t end up in the card.
- Dictation turns speech into text on your computer, without the internet. It takes up a little over 100 MB of memory while you use it, or almost 1 GB with the large model, and frees it after three minutes.
- The voice that reads to you works on your computer too, without the internet, and doesn’t keep what it says. It takes up about 180 MB of memory while you use it, and frees it a minute after it stops talking. The short titles come from a tiny model inside Steerbar: it only picks words from the name, it never makes any up.
- In `.steerbar`, in your user folder, it keeps the window’s position, your settings, the plugins and `registro.txt`, a technical log with no messages, commands or titles.
- If a window shows something Steerbar doesn’t understand, it writes down in `.steerbar`, in a file that starts with `ventana-`, which boxes and buttons the window has and how long the texts are, never what they say. It helps fix things if the app changes. With a file called `mirar.txt` in that folder, it always does this.
- **New versions.** Steerbar checks GitHub every six hours, without sending anything of yours. If there’s one, it downloads it, checks that it’s signed by the developer and switches to it on its own when nothing is waiting for you. The previous one is kept in the `version-anterior` folder, next to the program, in case you want to go back. If you open another Steerbar while this one is running, it only steps aside without asking you if the other one is signed and newer. To stop looking for them, turn off **Check for updates** in **Settings › General**.

## Known limits

- The card and the menu next to the clock are in Spanish and English. Changing Steerbar’s language leaves messages, commands and names just as they arrive; a plugin is described in your language only if its author has translated it. The Claude and ChatGPT windows have been tested in Spanish and English.
- In Claude, it doesn’t see Cowork. For projects and the cloud, only what’s open in its window.
- In regular ChatGPT chats it doesn’t see images, and the tokens are an estimate.
- Version 1.1 of the Hermes plugin needs the profile's local service and the Python runtime installed by Hermes. You can still read chats when the service is offline. Handle permanent permissions, batch operations and prompts that don't fit on the card in Hermes.
- The plan appears when the agent makes one. If there isn’t one, you see the latest actions instead.
- The voice that reads to you doesn’t speak Chinese or Japanese, and may say a name, an acronym or a stray word in another language in an odd way.
- Some games with anti-cheat (Vanguard, EasyAntiCheat…) may be suspicious of any window placed on top. With those, close Steerbar before you play.
- With a game running as administrator, Windows may not notice that you’ve released the dictation key. Tap it instead: once to start, once to finish and once to send.
- With a game in exclusive fullscreen, nothing shows on top. Use borderless window mode.
- If a company manages your Claude account, permission requests may only be answerable in Claude. Steerbar tells you so.
- If Claude Code goes online through a proxy (`HTTP_PROXY`), also set `NO_PROXY=127.0.0.1`. Otherwise, what it sends arrives through another program and Steerbar won’t accept it.
- With several terminal windows open, it may not know which one a session is in if that session doesn’t have a name yet.

## Uninstall it

In Windows, go to **Settings › Apps › Installed apps**, find **Steerbar** and click **Uninstall**. Before leaving, it disconnects from Claude and ChatGPT. To delete your settings, your plugins and the voices too, check the box that appears when you uninstall.

## Made by others

Dictation uses [TinyASR](https://github.com/dkaraush/tinyasr), by Telegram (GPL 3.0 license), with Silero VAD (MIT). The large model is Parakeet TDT 0.6B v3, by NVIDIA (CC BY 4.0), and runs on the sherpa-onnx engine (Apache 2.0) with ONNX Runtime (MIT).

The voice that reads to you is [Pokka Mini](https://github.com/bgub/pokka), by Ben Gubler (Apache 2.0), and includes Mimi, by Kyutai (CC BY 4.0). Its voices come from recordings by CSTR VCTK, Google FLEURS-R, SIWIS, Thorsten-Voice, IISc SYSPIN and Czech Speech Combined (CC BY 4.0), OpenTTS Ukrainian (Apache 2.0) and Kyutai, Voice-Zero and Mana-TTS (CC0). It tells which language a text is in from sentences by [Tatoeba](https://tatoeba.org) contributors (CC BY 2.0). The short titles come from [Aparté Titler](https://huggingface.co/apartejs/aparte-titler), by Paul Richez (MIT).

The full list, with every license, is in [the app’s notices](https://github.com/steerbar/steerbar/blob/main/app/THIRD-PARTY-NOTICES.txt) and [the plugins’ notices](https://github.com/steerbar/steerbar/blob/main/plugins/THIRD-PARTY-NOTICES.txt).

Claude belongs to Anthropic, and ChatGPT and Codex belong to OpenAI. Steerbar doesn’t belong to either company and isn’t affiliated with them.

## License

Steerbar is free software, under the [GPL 3.0](https://github.com/steerbar/steerbar/blob/main/LICENSE) license: you can use it, see how it’s made, change it and share it. If you distribute a version of your own, it has to carry the same license and its source code. It’s provided as is, with no warranty.

What’s in the `plugins/` folder is under the [MIT](https://github.com/steerbar/steerbar/blob/main/plugins/LICENSE) license: what you make with those pieces is yours and can carry any license you like.

The Steerbar name, the face and the logo aren’t covered by either one: a version of your own has to be called something else.

## For anyone working on the code

- `plugin/`: the plugin that goes inside Claude Code (JavaScript).
- `app/nucleo/`: receives the data, opens the plugins and serves it all to the interface (Rust). `cargo run -p steerbar-nucleo` opens it without a window, so you can see it in a browser.
- `app/ventana/`: the Windows window (Rust and Tauri).
- `app/idiomas/`: the translations. To add a language, start from `en.json` and follow the guide in that folder.
- `interfaz/`: the card. How it looks is in `tarjeta.css` and `skins.css`, and how it moves, in `movimiento.js`.
- `plugins/`: the ones that come with Steerbar, the example ones and the pieces for making more.

To build it on Windows, you need Rust and Microsoft’s C++ build tools. Then, inside `app`, run `cargo build --release --locked -p steerbar`. The comments and the folder names are in Spanish.
