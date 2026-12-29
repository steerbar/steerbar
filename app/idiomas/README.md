# Translate Steerbar

The template is [en.json](en.json). Each language has its own JSON file in this folder, named with its language code: `es`, `fr` or `pt-BR`, for example.

## Add a language

From the project root, with Node.js, make a copy of the template. For French:

```sh
node app/idiomas.mjs --new fr Français
```

1. Open `app/idiomas/fr.json`. `name` is what speakers of the language call it. In `messages`, translate the value to the right of each key. Save it as UTF-8.
2. Keep the placeholders in braces. You can change their order: in French, `input.write` could be `Écrire à {app}…`. Leave commands, keys, product names and `\n` line breaks where they belong.
3. For messages with plurals, the generator adds the forms your language needs, and the app picks one with `Intl.PluralRules`. `other` covers any form that’s missing. Keep `{count}` wherever a number is shown.
4. Generate the card’s file and check the translation:

```sh
node app/idiomas.mjs
node app/idiomas.mjs --check
```

Commit both the JSON file and `interfaz/catalogos.js`. The second one is generated so the card works offline, even when opened as a local file. The tray menu takes its labels from the same JSON when you build.

## Try it

Inside `app`, build with `cargo build --release --locked -p steerbar`. In **Getting started**, or by right-clicking the face and going to **Settings › General**, change the **Language**. Check the permission requests, the buttons, the tray menu and the compact size. Then close Steerbar and open it again to make sure it remembers your choice.

**Automatic** looks at your Windows display languages on startup. For each one, it tries the exact variant first and then the base language: `es-MX` uses `es` if there’s no Mexican variant. If none is available, it uses English. A language you pick yourself always wins. Conversations, names and commands stay as they are.
