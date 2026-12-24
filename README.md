# Recortador de Clips

Programa para Windows, hecho en Rust, que recorta y comprime grabaciones de horas sin subirlas ni copiarlas: el video se abre al momento desde donde está.

## Qué hace

- Reproduce el video y salta 1 s, 5 s, 30 s, 1 min o 5 min, o al minuto que escribas.
- Marca inicio y final, y deja ver el clip antes de guardarlo.
- **Recortar para Discord:** el clip queda en 10 MB o en los MB que elijas. Si hay que comprimir un video de más de 30 fps, pregunta si mantener los fps o bajarlos.
- **Calidad original:** recorta sin recomprimir.
- **Comprimir** un video entero o varios a la vez.
- **Pasar de MKV a MP4**, sin recomprimir cuando se puede.
- Comprime con la tarjeta gráfica (NVENC o Media Foundation) y, si no se puede, con el procesador (x264).
- Guarda los clips en la misma carpeta que el video original.

## Compilar

Con [Rust](https://rustup.rs) instalado:

```powershell
powershell -ExecutionPolicy Bypass -File compilar.ps1
```

El programa necesita `ffmpeg.exe` a su lado o en el PATH. Sirve cualquier FFmpeg con libx264; `ffmpeg-reducido.sh` compila en MSYS2 uno de unos 18 MB con solo lo necesario.

## Archivos

| Archivo | Para qué |
|---|---|
| `src/main.rs` | Ventana y controles |
| `src/motor.rs` | Recorte y compresión con FFmpeg |
| `src/video.rs` | Reproductor (Media Foundation) |
| `src/lienzo.rs` | Dibujo (Direct2D) |
| `examples/` | Pruebas del motor y del reproductor |