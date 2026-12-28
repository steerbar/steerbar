# Traducir Steerbar

La plantilla es [en.json](en.json). Cada idioma tiene un archivo JSON en esta carpeta. El nombre del archivo usa un código de idioma, por ejemplo `es`, `fr` o `pt-BR`.

## Añadir un idioma

Desde la raíz del proyecto, con Node.js, crea una copia de la plantilla. Para francés se haría así.

```sh
node app/idiomas.mjs --new fr Français
```

1. Abre `app/idiomas/fr.json`. En `name` va el nombre del idioma tal como lo llaman sus hablantes. En `messages`, traduce los valores a la derecha de cada clave. Guarda en UTF-8.
2. Mantén las variables entre llaves. Puedes cambiar su orden. En `input.write`, por ejemplo, el valor en francés podría ser `Écrire à {app}…`. Deja los comandos, las teclas, los nombres de productos y los saltos `\n` donde corresponda.
3. En los mensajes con plurales, el generador prepara las formas del idioma. La aplicación elige la forma con `Intl.PluralRules`. La forma `other` cubre las que falten. Conserva `{count}` cuando se muestre una cifra.
4. Genera el archivo de la tarjeta y comprueba la traducción.

```sh
node app/idiomas.mjs
node app/idiomas.mjs --check
```

Guarda en Git tanto el JSON como `interfaz/catalogos.js`. Este último se genera para que la tarjeta funcione sin internet, incluso al abrirla como archivo local. Al compilar, la bandeja de Windows lee las etiquetas del mismo JSON.

## Probarlo

Compila desde `app` con `cargo build --release --locked -p steerbar`. En **Primeros pasos** o haciendo clic derecho sobre la cara, cambia **Idioma** y comprueba los avisos de permisos, los botones, el menú junto al reloj y el tamaño compacto. Cierra y vuelve a abrir Steerbar para comprobar que recuerda la elección.

**Automático** consulta los idiomas de interfaz de Windows al arrancar. Para cada uno busca la variante exacta y después su idioma base. Por ejemplo, `es-MX` usa `es` si falta la variante mexicana. Si no encuentra ninguno, usa inglés. Una elección manual tiene prioridad. Las conversaciones, los nombres y los comandos conservan su contenido original.

## When translating into another language

Use `node app/idiomas.mjs --new fr Français` from the project root, replacing the language code and native name. Translate the values in the new JSON file. Keep keys, placeholders such as `{app}`, and line breaks intact. Check plural forms for your language. Run `node app/idiomas.mjs`, then `node app/idiomas.mjs --check`. Commit both the JSON file and `interfaz/catalogos.js`. Rebuild Steerbar and select the language under **Options → Language**.
