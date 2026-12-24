# Recortador de Clips

Programa para Windows, hecho en Rust, que recorta y comprime grabaciones de horas sin subirlas ni copiarlas: el video se abre al momento desde donde está.

![Ventana del Recortador de Clips con un clip de 25 segundos ya guardado](captura.png)

## Qué hace

- Reproduce el video y salta 1 s, 5 s, 30 s, 1 min o 5 min, o al minuto que escribas.
- Marca inicio y final, y deja ver el clip antes de guardarlo.
- **Recortar para Discord:** el clip queda en 10 MB o en los MB que elijas. Si hay que comprimir un video de más de 30 fps, pregunta si mantener los fps o bajarlos.
- **Calidad original:** recorta sin recomprimir.
- **Comprimir** un video entero o varios a la vez.
- **Pasar de MKV a MP4**, sin recomprimir cuando se puede.
- Comprime con la tarjeta gráfica (NVENC o Media Foundation) y, si no se puede, con el procesador (x264).
- Guarda los clips en la misma carpeta que el video original.

## Instalar

1. Descarga **Instalar-Recortador-de-Clips.exe** de la [última versión](https://github.com/ALetsee/recortador-de-clips/releases/latest).
2. Ábrelo. Instala todo (también FFmpeg), crea los accesos directos y abre el programa.

No pide permisos de administrador. Como el instalador no está firmado, Windows puede mostrar un aviso la primera vez: «Más información» → «Ejecutar de todas formas».

**Se actualiza solo:** al abrirse mira si hay una versión nueva en este repositorio, la descarga, comprueba su huella SHA-256 y la deja lista para la próxima vez que lo abras. No envía ningún dato tuyo ni de tus videos.

Para quitarlo: Configuración de Windows → Aplicaciones → Recortador de Clips.

## Compilar

Con [Rust](https://rustup.rs) instalado:

```powershell
powershell -ExecutionPolicy Bypass -File compilar.ps1
```

El programa necesita `ffmpeg.exe` a su lado o en el PATH. Sirve cualquier FFmpeg con libx264; `ffmpeg-reducido.sh` compila en MSYS2 uno de unos 18 MB con solo lo necesario.

## Publicar una versión nueva

1. Sube el número de `version` en `Cargo.toml`.
2. Ejecuta `publicar.ps1 -Ffmpeg ruta\ffmpeg.exe`. Deja en `publicar\` el instalador y `version.txt`.
3. Crea una Release con la etiqueta `vX.Y.Z` y sube esos dos archivos.

## Archivos

| Archivo | Para qué |
|---|---|
| `src/main.rs` | Ventana y controles |
| `src/motor.rs` | Recorte y compresión con FFmpeg |
| `src/video.rs` | Reproductor (Media Foundation) |
| `src/actualizar.rs` | Actualizaciones y desinstalar |
| `src/bin/instalador.rs` | Instalador en un solo .exe |
| `src/lienzo.rs` | Dibujo (Direct2D) |
| `examples/` | Pruebas del motor y del reproductor |

## FFmpeg

El instalador incluye [FFmpeg](https://ffmpeg.org) 9.0.3 con [x264](https://www.videolan.org/developers/x264.html), bajo la licencia GPL. Está compilado sin cambios desde su código oficial con `ffmpeg-reducido.sh`, donde están las opciones y versiones usadas.
