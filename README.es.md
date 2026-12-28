# Steerbar

[English](README.md) · **Español**

**Una barra flotante para Windows 11 que enseña en directo lo que hacen Claude y ChatGPT, y desde la que les contestas sin salir de lo que estés haciendo.**

[**Descargar para Windows**](https://github.com/steerbar/steerbar/releases/latest/download/Steerbar-instalador.exe) · [steer.bar](https://steer.bar) · [Documentación](https://steer.bar/instalar.html) · [Invítame a un café](https://ko-fi.com/steerbar)

<p>
  <img src="https://steer.bar/imagenes/trabaja.webp" width="32%" alt="La tarjeta mientras Claude trabaja, con su plan y lo que hace ahora">
  <img src="https://steer.bar/imagenes/permiso.webp" width="32%" alt="Un permiso, con el comando entero y los botones para permitirlo o denegarlo">
  <img src="https://steer.bar/imagenes/chatgpt.webp" width="32%" alt="La tarjeta con una conversación de ChatGPT">
</p>

- **Mira de reojo:** qué hace cada agente, cuánto lleva, qué le queda del plan y cuánto has gastado.
- **Con la aplicación o en la terminal:** Claude Code sale y se contesta igual en las dos.
- **Contesta desde ahí:** permisos con el comando entero delante, preguntas y mensajes. También con la voz, sin internet.
- **No molesta:** no quita el foco a tu juego ni sale en tus capturas, y sigue funcionando con las ventanas tapadas.
- **No gasta tokens** ni usa ninguna API de IA. Lo que ves se queda en tu ordenador.
- **Se amplía con [plugins](plugins/LEEME.md):** otros agentes y [apariencias](plugins/APARIENCIAS.md). El primero, en dos minutos.

## Instalarla

Descarga el instalador y ábrelo. Windows avisará de que no reconoce el programa, porque su firma es de pago y todavía no la tiene: pulsa **Más información** y **Ejecutar de todas formas**.

Habla español e inglés, y sigue el idioma de Windows. Puedes elegir otro en **Primeros pasos** o con un clic derecho en la cara, en **Opciones → Idioma**. Para añadir un idioma, sigue la [guía de traducción](app/idiomas/README.md).

La guía completa, con los límites conocidos y cómo se quita, está en [LEEME.md](LEEME.md).

## Compilarla

Hacen falta Rust y las herramientas de C++ de Microsoft. Dentro de `app`:

```
cargo build --release --locked -p steerbar
```

Cómo está repartido el código, en [LEEME.md](LEEME.md#para-quien-toque-el-código).

## Licencia

[GPL 3.0](LICENSE), y [MIT](plugins/LICENSE) para lo de `plugins/`. El nombre Steerbar, la cara y el logo no van en ninguna de las dos.

Steerbar no es de Anthropic ni de OpenAI, ni tiene relación con ellas.
