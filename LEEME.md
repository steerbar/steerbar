# Steerbar

[English](GUIDE.md) · **Español**

Una ventana flotante para Windows 11 que enseña en directo lo que hacen Claude y ChatGPT, y desde la que les escribes, les das permisos y contestas a sus preguntas sin salir de lo que estés haciendo.

Trae lo justo. Otros agentes, apariencias y más cosas se añaden con [plugins](plugins/LEEME.md), y puede hacerlos cualquiera.

## Ponerlo en marcha

1. Descarga [Steerbar-instalador.exe](https://github.com/steerbar/steerbar/releases/latest/download/Steerbar-instalador.exe) y ábrelo. Se instala solo para ti y no pide permisos de administrador. Windows avisará de que no reconoce el programa, porque su firma es de pago y todavía no la tiene: pulsa **Más información** y **Ejecutar de todas formas**.
2. Al abrirla salen los **Primeros pasos**: conectar Claude, ChatGPT, cómo se ve y cómo la usas. Puedes saltarlos y repetirlos cuando quieras desde **Opciones**. Después, Steerbar se recoge en una cara flotante: pasa el ratón por ella para abrirla.
3. Pulsa **Conectar Claude**. Esto copia un plugin en `.claude\skills\steerbar`, dentro de tu carpeta de usuario. No cambia nada más.
4. Abre una conversación nueva en la pestaña **Code** de Claude. Aparecerá sola en Steerbar. De las que ya estaban abiertas verás qué hacen y su plan mientras las tengas en la ventana de Claude. Para contestar aquí también sus permisos, cierra Claude del todo, desde su icono junto al reloj, y vuelve a abrirlo. Solo pasa esta primera vez: cuando Steerbar se actualiza, siguen como si nada.
5. **En una terminal**, sin la aplicación, abre `claude` como siempre y sale sola. Si ya estaba abierta verás cómo se llama, qué va haciendo y lo último que ha contestado; para escribirle y contestar aquí sus permisos, escribe `/reload-plugins` en ella: no hace falta cerrarla. Si aun así no conecta, ciérrala y vuelve a abrirla con `claude --continue`.
6. El chat normal de **ChatGPT**, como Instant, y el de **Claude** salen en su pestaña cuando abres su ventana. Las conversaciones de Codex que corren en tu ordenador salen solas. Para contestar aquí los permisos de Codex, pulsa **＋** y **Contestar aquí sus permisos**. Después, en los ajustes de ChatGPT, entra en **Hooks** y da por bueno el de Steerbar: hasta entonces, ChatGPT te los pide él.

## Usarlo

### Mirar

- **Siempre a la vista:** qué hace el agente ahora y cuánto lleva, el plan con sus puntos, el título de la conversación y tu uso de las 5 horas, o el de la semana si es el que está a punto de acabarse.
- **Los mensajes en curso y las capturas** agrandan la tarjeta un rato. Con el ratón encima puedes leerlos sin que se recojan. El botón de la foto recupera las capturas.
- **Cuando termina**, el resultado se abre en un panel de lectura. Puedes copiarlo, responder o dejar que se recoja solo. Si tienes un borrador o un permiso pendiente, el resultado espera. Si acaban varias, salen de una en una.
- **Los iconos de la barra** son los agentes: Claude, ChatGPT y los que añadan tus plugins. Pulsa uno para ver sus conversaciones; vuelve a pulsarlo para abrir la lista. Con doble clic se intenta traer delante su aplicación, o la terminal donde esté. Cada uno tiene su color, y se ve antes de entrar.
- **Las pestañas** son las conversaciones abiertas. Mientras no elijas ninguna, la tarjeta va sola a la que esté trabajando. Si otra te necesita, pasa a ella; si te vuelves a la tuya, la deja para luego. Cada una guarda lo que estabas escribiendo, y la del chat normal de ChatGPT lleva un rayo. Se llaman como en Claude y, mientras no tengan nombre, como tu primer mensaje. Las que lanza un programa con `claude -p` no tienen pestaña: están en la lista, y salen si te piden algo.
- **Las marcas** dicen qué pasa donde no miras: coral si trabaja, amarilla si te espera y verde si ha terminado y no lo has visto. La cara y su punto de color dicen lo mismo de un vistazo.
- **Todas las conversaciones:** pulsa en el título de la tarjeta, o en la flecha que sale cuando hay más de cinco. En esa lista también se vuelve a **Automático**.
- **El anillo de contexto** abre **Rendimiento**: el ritmo, el contexto, los límites y la **Partida**, el marcador de toda la conversación (tiempo trabajado, acciones, tokens, mejor racha sin fallos, archivos, permisos y subagentes). Pasa el ratón por encima para ver **Subagentes** y **Respuesta completa**.

### Contestar

- **Permisos y preguntas:** contesta con los botones, o escribe para denegar y decir qué hacer. También puedes contestar en la aplicación; Steerbar se entera y retira el aviso. **Siempre** guarda una regla para ese proyecto: la enseña debajo, y hay que mantenerlo pulsado para que cuente.
- **Antes de permitir lo ves entero:** el comando o el archivo, y también los caracteres que no se ven, marcados con su número, como `‹U+202E›`. En un plan se ven también las marcas del texto, como los asteriscos, y adónde lleva cada enlace. Lo que es demasiado largo para enseñarlo entero solo se contesta en su aplicación.
- **Si pregunta un subagente**, sale una pestaña ámbar con un escudo y el número de solicitudes. Ábrela y elige cuál contestar. Cada una conserva su borrador, y mientras tanto puedes seguir escribiendo en el chat.

### Escribir

- **Un mensaje:** pasa el ratón por encima, pulsa en el cuadro de texto, escribe y pulsa Enter. Al enviar, el foco vuelve a lo que estabas usando. Escape también te devuelve.
- **Una conversación nueva:** pulsa **＋**, elige **Sesión nueva de Claude** o **Chat nuevo de ChatGPT** y escribe el primer mensaje. Se abre en la ventana de la aplicación, que tiene que estar abierta, sin ponerse delante. La de Claude usa la carpeta que tenga puesta allí. Si su aplicación no está abierta y tienes Claude Code, empieza en una terminal nueva, en la carpeta de la última sesión abierta en la que hayas escrito o, si no hay ninguna, en tu carpeta de usuario.
- **Dictado:** la primera vez, el micrófono te ofrece descargarlo. Son 522 MB, de GitHub, y ocupa unos 700. Después:
  - **Mantén Ctrl + º** (la tecla a la izquierda del 1) y habla, aunque estés en un juego. Al soltarla termina, y un toque manda el mensaje.
  - **Un toque sin nada escrito**, o el micrófono, te deja las manos libres. Termina solo cuando te callas.
  - Lo dictado también sirve para contestar a una pregunta o para denegar un permiso y decir qué hacer.
- **Recortar la pantalla:** botón derecho en el botón de la foto, y arrastra. Se copia al soltar; Escape o el botón derecho cancelan. Desde la miniatura puedes abrir Claude o ChatGPT, elegir la conversación y pegar con Ctrl + V.

### Colocarla a tu gusto

- **Mover:** arrastra cualquier parte de la tarjeta. Al moverla se recogen la barra y el cuadro de escribir, y vuelven a salir al soltarla. Si la pones en la mitad de abajo de la pantalla, crece hacia arriba. Con doble clic en una franja libre de un lado pasa al otro lado del monitor; en la de arriba o la de abajo, cambia de altura.
- **Mover desde cualquier sitio:** mantén Mayús y arrastra con el botón derecho, incluso sobre otra aplicación o en otra pantalla. Suelta despacio para colocarla con precisión o dale un empujón para que se deslice y frene sola. Este atajo reserva Mayús + botón derecho aunque no arrastres. Para liberarlo, desmarca **Mover desde cualquier sitio con Mayús + botón derecho** en el menú del icono junto al reloj.
- **Dejarla quieta:** la chincheta, arriba a la derecha, fija la tarjeta donde está, y así sigue la próxima vez que la abras. Mientras esté puesta no se mueve ni cambia de tamaño al arrastrar. Púlsala otra vez para soltarla.
- **Tamaño:** arrastra una esquina para ajustar el ancho, entre 294 y 400 píxeles.
- **Recogerla:** la **×** de la barra la deja en la cara. La de un panel cierra el panel. La de una pestaña, o el clic central, la oculta sin cerrar la conversación: para recuperarla, búscala en la lista. Los permisos pendientes sí se enseñan. Tras unos minutos sin nada se recoge sola: uno, cinco, diez, quince o nunca.
- **Pestañas a tu manera:** clic derecho en una para cambiarle el nombre, fijarla o incluirla en tu selección. Clic derecho en el icono de un agente para filtrar; en Claude puedes quedarte con un proyecto. **Todas** recupera la vista de antes.
- **Clara u oscura:** en **＋ › Apariencia**. Los plugins pueden traer más.
- **Opciones:** clic derecho en la cara, o en **＋**. Las animaciones se quedan quietas si Windows tiene puesto el movimiento reducido.
- **Idioma.** En **Primeros pasos** o **Opciones**, elige **Automático**, **Español** o **English**. Automático usa el primer idioma de Windows que tenga traducción. Si ninguno está disponible, usa inglés. La elección se guarda en este equipo y se aplica al momento.
- **Tus capturas de pantalla:** Steerbar no sale en ninguna. Si quieres que salga en las tuyas, marca **Que salga en mis capturas de pantalla** en el menú del icono junto al reloj. En las que hace un agente no sale nunca.
- **Salir:** botón derecho en ese mismo icono, y **Salir**.

## Plugins y apariencias

En **＋ › Plugins** se ven los que hay, se encienden y se apagan. Para poner uno, pulsa **Abrir la carpeta de los plugins**, copia dentro la suya y saldrá en la lista.

- **Uno nuevo sale apagado.** Antes de encenderlo se ve qué programa abre y qué podrás hacer con él. Un plugin puede hacer en tu ordenador lo mismo que tú: enciéndelo solo si te fías de quien lo hace.
- **Si su carpeta cambia**, Steerbar te pide que lo des por bueno otra vez. Mira lo que hay dentro de cada archivo, no solo su fecha, y lo comprueba cada vez que lo abre.
- **Un plugin no aprueba permisos ni manda mensajes** a Claude ni a ChatGPT. Si trae un agente, tú le escribes y le contestas a él desde la tarjeta, si él lo admite. Si escucha a los demás, se dice claramente antes de encenderlo.
- **Las apariencias** se eligen en **＋ › Apariencia**. Solo cambian colores, letra, tamaños y fondos: no ejecutan nada.

Hay tres hechos por Steerbar. Van aparte, en [Steerbar-plugins.zip](https://github.com/steerbar/steerbar/releases/latest/download/Steerbar-plugins.zip): descomprímelo y copia las que quieras en la carpeta de los plugins.

| Plugin | Qué hace |
| --- | --- |
| **Hermes** | Enseña en directo las conversaciones de Hermes de este ordenador, en todos sus perfiles. Solo mira |
| **Pi** | Lo mismo con las de Pi. Solo mira |
| **Apariencias de Mati** | Papel cálido para Claude, grafito para ChatGPT y negro con espectro para Hermes |

¿Quieres hacer uno? La [guía](plugins/LEEME.md) empieza con un agente entero en 40 líneas, y la de [apariencias](plugins/APARIENCIAS.md), con dos archivos.

## Con ChatGPT

- De Codex salen solas las conversaciones que corren en tu ordenador. Las que corren en la nube, aunque usen tus archivos, no apuntan nada aquí: se ve la que tengas abierta en su ventana, con qué hace en cada momento, lo que dice y lo que tarda. Sus permisos, su plan y sus subagentes, no.
- Del chat normal se ve la conversación que tengas abierta en su ventana. Si la acabas de abrir minimizada, no enseña nada hasta que la mires una vez.
- Lee tu mensaje al acabar el turno, no a mitad. Si estaba libre, tarda unos segundos; en Codex, hasta 10. Steerbar te dice cuándo lo ha leído y, si no llega, te lo devuelve al cuadro de texto.
- Si has parado a Codex, no lee mensajes hasta que le escribas en su ventana.
- Los permisos de Codex se permiten o se deniegan de uno en uno: no hay **Siempre**. Si tienes ChatGPT delante, o pulsas **Contestar en ChatGPT**, te los pide él. También mientras maneja el ratón o el teclado, para que no pueda pulsar él mismo tu respuesta.
- Si en ChatGPT has elegido que los permisos los revise él solo, Steerbar no se mete. Esas revisiones salen agrupadas en **Subagentes**.
- Algunas preguntas lo dejan parado hasta que contestes en su ventana. Steerbar te las enseña enteras, pero esas no las puede contestar.
- No apunta su plan si no se lo activas. En **＋**, pulsa **Activar su plan**: Steerbar cambia solo ese ajuste de ChatGPT, y vale para las conversaciones que empieces después.

## Con los proyectos y las sesiones en la nube de Claude

- No corren en tu ordenador, así que Steerbar las lee de la ventana de Claude. Sale la que tengas abierta, aunque la ventana esté tapada.
- Se ven el título, el plan, qué hace en cada momento, sus mensajes y cuánto lleva desde que Steerbar lo ve. Los subagentes y las capturas, no.
- Puedes escribirles también mientras trabajan. Si piden permiso, se contesta en Claude.

## Cómo funciona

- **Todo se queda en tu ordenador.** No usa ninguna API de IA y no gasta tokens: solo se gastan los de los mensajes que tú envías.
- **Claude Code:** un plugin dentro de él manda lo que pasa en cada sesión a Steerbar, por `127.0.0.1`. Antes comprueba que quien escucha es Steerbar. Y en Windows, por una sesión que Claude Code tiene apuntada como abierta solo puede hablar él. Qué terminales hay lo mira en `.claude\sessions`, donde Claude Code lo apunta; de las que no están conectadas lee también su conversación, en `.claude\projects`.
- **Los chats normales** de ChatGPT y de Claude no guardan nada en el ordenador. Steerbar lee su ventana como lo haría un lector de pantalla, y por la misma vía escribe en su cuadro y pulsa enviar. No la pone delante ni te quita el foco. Los proyectos y las sesiones en la nube de Claude, y las de Codex en la nube, igual.
- **Codex en tu ordenador:** lee los archivos donde él apunta cada conversación, en `.codex`. Tus mensajes los deja en su cola, la misma que usa su programa de terminal. Si una versión nueva la cambia, Steerbar no escribe nada y te lo dice.
- **Los plugins** son programas aparte, atados a Steerbar: si se cierra, se cierran. Hablan con ella por su entrada y su salida, sin puertos ni claves.
- **Solo la ventana de Steerbar aprueba permisos.** Su clave vive en la memoria. La del plugin de Claude, que está en el disco, no sirve para eso. Tampoco para cambiar un permiso que ya estás viendo.
- No hace fotos de la pantalla ni cambia nada en las aplicaciones. Mientras un agente mira tu pantalla o mueve el ratón, no sale en su captura, sus clics la atraviesan y lo que teclea no entra en ella.
- El dictado pasa la voz a texto en tu ordenador, sin internet. Ocupa casi 1 GB de memoria mientras lo usas y la suelta a los tres minutos.
- En `.steerbar`, en tu carpeta de usuario, guarda la posición de la ventana, tus ajustes, los plugins y `registro.txt`, un registro técnico sin mensajes, comandos ni títulos.
- Si una ventana enseña algo que Steerbar no entiende, apunta en `.steerbar`, en un archivo que empieza por `ventana-`, qué cajas y botones tiene y cuánto miden los textos, nunca lo que dicen. Sirve para arreglarlo si la aplicación cambia. Con un archivo `mirar.txt` en esa carpeta, lo apunta siempre.
- **Las versiones nuevas** las busca en GitHub cada seis horas, sin mandar nada tuyo. Si hay una, la descarga, comprueba que la ha firmado quien hace Steerbar y se cambia sola cuando no hay nada esperándote. La anterior se guarda en la carpeta `version-anterior`, al lado del programa, por si quieres volver. Si abres otro Steerbar con este en marcha, solo le deja el sitio sin preguntarte si lleva la firma de una versión posterior. Para que no las busque, desmarca **Buscar versiones nuevas** en **Opciones**.

## Límites conocidos

- La tarjeta y el menú junto al reloj están en español e inglés. Cambiar el idioma de Steerbar conserva los mensajes, las órdenes y los nombres tal como llegan; la descripción de un plugin sale en tu idioma solo si quien lo hizo la ha traducido. Las ventanas de Claude y de ChatGPT se han probado en español y en inglés.
- De Claude no ve Cowork. De los proyectos y la nube, solo lo que haya abierto en su ventana.
- Del chat normal de ChatGPT no ve las imágenes, y sus tokens son una estimación.
- A Hermes y a Pi todavía no se les escribe desde aquí.
- El plan sale cuando el agente hace uno. Si no lo hay, en su lugar salen las últimas acciones.
- Algunos juegos con antitrampas (Vanguard, EasyAntiCheat…) pueden sospechar de cualquier ventana puesta encima. Con esos, cierra Steerbar antes de jugar.
- Con un juego abierto como administrador, Windows puede no avisar de que has soltado la tecla del dictado. Úsala a toques: uno para empezar, otro para terminar y otro para mandar.
- Con un juego en pantalla completa exclusiva no se ve nada encima. Usa el modo ventana sin bordes.
- Si tu cuenta de Claude la gestiona una empresa, puede que los permisos solo se puedan contestar en Claude. Steerbar te lo dice.
- Si Claude Code sale a internet por un proxy (`HTTP_PROXY`), pon también `NO_PROXY=127.0.0.1`. Si no, lo que cuenta llega a través de otro programa y Steerbar no lo acepta.
- Con varias ventanas de terminal abiertas, de una sesión que aún no tiene nombre puede no saber en cuál está.

## Quitarlo

En Windows, entra en **Configuración › Aplicaciones › Aplicaciones instaladas**, busca **Steerbar** y pulsa **Desinstalar**. Antes de irse se desconecta de Claude y de ChatGPT. Para borrar también tus ajustes, tus plugins y el dictado, marca la casilla que sale al desinstalar.

## De otros

El dictado usa el modelo Parakeet TDT 0.6B v3, de NVIDIA (licencia CC BY 4.0), y el motor sherpa-onnx (Apache 2.0) con ONNX Runtime (MIT).

Claude es de Anthropic, y ChatGPT y Codex, de OpenAI. Steerbar no es de ninguna de las dos ni tiene relación con ellas.

## Licencia

Steerbar es software libre, con la licencia [GPL 3.0](https://github.com/steerbar/steerbar/blob/main/LICENSE): puedes usarla, mirar cómo está hecha, cambiarla y compartirla. Si repartes una versión tuya, tiene que llevar la misma licencia y su código. Se ofrece tal cual, sin garantía.

Lo de la carpeta `plugins/` lleva la [MIT](https://github.com/steerbar/steerbar/blob/main/plugins/LICENSE): lo que hagas con esas piezas es tuyo y puede llevar la licencia que quieras.

El nombre Steerbar, la cara y el logo no van en ninguna de las dos: una versión tuya tiene que llamarse de otra manera.

## Para quien toque el código

- `plugin/`: el plugin que va dentro de Claude Code (JavaScript).
- `app/nucleo/`: recibe los datos, abre los plugins y lo sirve todo a la interfaz (Rust). `cargo run -p steerbar-nucleo` lo abre sin ventana, para verlo en un navegador.
- `app/ventana/`: la ventana de Windows (Rust y Tauri).
- `app/idiomas/`: las traducciones. Para añadir un idioma, parte de `en.json` y sigue la guía de esa carpeta.
- `interfaz/`: la tarjeta. Cómo se ve está en `tarjeta.css` y en `skins.css`, y cómo se mueve, en `movimiento.js`.
- `plugins/`: los que vienen con Steerbar, los de ejemplo y las piezas para hacer otros.

Para compilar en Windows hacen falta Rust y las herramientas de C++ de Microsoft: dentro de `app`, `cargo build --release --locked -p steerbar`.
