# Steerbar

**English** · [Español](https://steer.bar/instalar.html)

**A floating bar for Windows 11 that shows what Claude and ChatGPT are doing in real time, and lets you reply without leaving what you’re doing.**

[**Download for Windows**](https://github.com/steerbar/steerbar/releases/latest/download/Steerbar-instalador.exe) · [steer.bar](https://steer.bar/en/) · [Documentation](https://steer.bar/en/install.html) · [Buy me a coffee](https://ko-fi.com/steerbar)

<p>
  <img src="https://steer.bar/en/imagenes/trabaja.webp" width="32%" alt="The card while Claude works, with its plan and what it’s doing now">
  <img src="https://steer.bar/en/imagenes/permiso.webp" width="32%" alt="A permission request, with the whole command and the buttons to allow or deny it">
  <img src="https://steer.bar/en/imagenes/chatgpt.webp" width="32%" alt="The card with a ChatGPT conversation">
</p>

- **See it at a glance:** what each agent is doing, how long it has taken, what’s left of its plan and how much you’ve used.
- **With the app or in the terminal:** Claude Code shows up and takes your replies the same way in both.
- **Reply from there:** permission requests with the whole command in front of you, questions and messages. By voice too, without the internet.
- **It reads out loud** what the agent says as it works and its reply, if you want. The voice is a separate download and works without the internet too.
- **It stays out of your way:** it doesn’t take the focus from your game or appear in your screenshots, and it keeps working when the windows are covered.
- **It doesn’t spend tokens** or use any AI API. What you see stays on your computer.
- **It grows with [plugins](plugins/README.md):** other agents, [themes](plugins/THEMES.md) and [backdrops](plugins/README.md#a-backdrop), like glass that refracts your screen. Your first one takes two minutes.

## Install it

Download the installer and open it. Windows will warn you that it doesn’t recognize the app, because code signing costs money and Steerbar doesn’t have it yet: click **More info** and then **Run anyway**.

It speaks English and Spanish, and follows your Windows language. You can switch in **Getting started**, or by right-clicking the face and going to **Settings › General**. To add a language, follow the [translation guide](app/idiomas/README.md).

The full guide, with the known limits and how to uninstall it, is in [GUIDE.md](GUIDE.md).

## Build it

You need Rust and Microsoft’s C++ tools. Inside `app`:

```
cargo build --release --locked -p steerbar
```

How the code is laid out is in [GUIDE.md](GUIDE.md#for-anyone-working-on-the-code).

## License

[GPL 3.0](LICENSE), and [MIT](plugins/LICENSE) for what’s in `plugins/`. The Steerbar name, the face and the logo aren’t covered by either one.

Steerbar isn’t made by Anthropic or OpenAI, and isn’t affiliated with them.
