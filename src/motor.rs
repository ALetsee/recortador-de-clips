//! Recorte y compresión con FFmpeg. Mismas reglas que la versión web (server.ps1),
//! pero leyendo el video donde está, sin copiarlo antes.

use std::io::{BufRead, BufReader, Read};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

const SIN_VENTANA: u32 = 0x0800_0000;
pub const MIB: f64 = 1_048_576.0;

#[derive(Clone, Debug, Default)]
pub struct Info {
    pub path: PathBuf,
    pub name: String,
    pub dur: f64,
    pub size: u64,
    pub w: u32,
    pub h: u32,
    pub fps: f64,
    pub audio: usize,
    pub vcodec: String,
    /// Todas las pistas de audio son de las que cualquier reproductor de MP4 entiende.
    pub audio_mp4: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Modo {
    /// Recorte sin recomprimir.
    Original,
    /// Recorte que tiene que caber en los MB elegidos.
    Peso,
    /// El clip entero comprimido a los MB elegidos.
    Completo,
    /// El video entero a MP4, sin recomprimir si se puede.
    Mp4,
}

#[derive(Clone)]
pub struct Pedido {
    pub info: Info,
    pub a: f64,
    pub b: f64,
    pub modo: Modo,
    pub mb: f64,
    /// Fotogramas por segundo como mucho; sin nada, se decide según lo que quepa.
    pub fps: Option<f64>,
    /// Comprimir con la tarjeta gráfica.
    pub gpu: bool,
}

/// Para poder cancelar desde la ventana.
#[derive(Default)]
pub struct Control {
    pub cancelado: AtomicBool,
    hijo: Mutex<Option<Child>>,
}

impl Control {
    pub fn cancelar(&self) {
        self.cancelado.store(true, Ordering::SeqCst);
        if let Some(h) = self.hijo.lock().unwrap().as_mut() {
            let _ = h.kill();
        }
    }
    pub fn esta_cancelado(&self) -> bool {
        self.cancelado.load(Ordering::SeqCst)
    }
}

pub fn ffmpeg() -> Option<PathBuf> {
    let junto = std::env::current_exe().ok()?.parent()?.join("ffmpeg.exe");
    if junto.is_file() {
        return Some(junto);
    }
    std::env::split_paths(&std::env::var_os("PATH")?).map(|d| d.join("ffmpeg.exe")).find(|p| p.is_file())
}

fn orden(ff: &Path) -> Command {
    let mut c = Command::new(ff);
    c.creation_flags(SIN_VENTANA).stdin(Stdio::null());
    c
}

/// Lee duración, tamaño, fps y pistas de audio de lo que cuenta FFmpeg (así no hace falta ffprobe).
pub fn leer(ff: &Path, path: &Path) -> Result<Info, String> {
    let size = std::fs::metadata(path).map_err(|_| "No encuentro ese archivo.".to_string())?.len();
    let o = orden(ff).args(["-hide_banner", "-i"]).arg(path).output().map_err(|e| format!("No pude abrir FFmpeg: {e}"))?;
    let t = String::from_utf8_lossy(&o.stderr);
    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    interpretar(&t, Info { path: path.into(), name, size, ..Default::default() })
}

/// «h264 (High), yuv420p…» → «h264».
fn codec(s: &str) -> &str {
    s.split([' ', ',']).next().unwrap_or("")
}

fn interpretar(t: &str, mut i: Info) -> Result<Info, String> {
    let mut video = false;
    i.audio_mp4 = true;
    for l in t.lines().map(str::trim) {
        if let Some(r) = l.strip_prefix("Duration: ") {
            i.dur = r.split(',').next().and_then(tiempo).unwrap_or(0.0);
        }
        if !l.starts_with("Stream #0:") {
            continue;
        }
        if let Some((_, c)) = l.split_once(": Audio: ") {
            i.audio_mp4 &= ["aac", "mp3", "ac3", "eac3"].contains(&codec(c));
            i.audio += 1;
        }
        let Some((_, v)) = l.split_once(": Video: ") else { continue };
        if video {
            continue;
        }
        video = true;
        i.vcodec = codec(v).into();
        i.fps = 30.0;
        for p in v.split(", ") {
            if let Some((w, h)) = p.split(' ').next().and_then(|q| q.split_once('x')) {
                if let (Ok(w), Ok(h)) = (w.parse(), h.parse()) {
                    if i.w == 0 {
                        (i.w, i.h) = (w, h);
                    }
                }
            }
            if let Some(f) = p.strip_suffix(" fps") {
                i.fps = match f.strip_suffix('k') {
                    Some(k) => k.parse::<f64>().unwrap_or(0.03) * 1000.0,
                    None => f.parse().unwrap_or(30.0),
                };
            }
        }
    }
    if !video {
        return Err("No pude leer ese archivo como video.".into());
    }
    Ok(i)
}

/// «1:02:03.5», «62:03» o «3723.5» a segundos.
pub fn tiempo(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    if s.is_empty() {
        return None;
    }
    let mut n = 0.0;
    for p in s.split(':') {
        let v: f64 = p.parse().ok()?;
        if !v.is_finite() || v < 0.0 {
            return None;
        }
        n = n * 60.0 + v;
    }
    Some(n)
}

/// Los clips se guardan donde está su video.
pub fn carpeta_de(video: &Path) -> PathBuf {
    let p = std::path::absolute(video).unwrap_or_else(|_| video.to_path_buf());
    p.parent().map(Path::to_path_buf).unwrap_or(p)
}

fn libre(dir: &Path, base: &str, ext: &str) -> PathBuf {
    let mut p = dir.join(format!("{base}{ext}"));
    let mut i = 2;
    while p.exists() {
        p = dir.join(format!("{base} ({i}){ext}"));
        i += 1;
    }
    p
}

/// Cómo se reparten los MB al comprimir.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Plan {
    ak: u32,
    vk: f64,
    /// Alto en píxeles del resultado.
    pub alto: u32,
    /// A cuántos fps se baja, si se bajan.
    fps: Option<f64>,
}

impl Plan {
    /// Nada si no cabe con una calidad decente.
    pub fn nuevo(i: &Info, dur: f64, meta: f64, fps: Option<f64>) -> Option<Plan> {
        let total = meta * 8.0 / 1000.0 / dur;
        let ak = if i.audio == 0 { 0 } else if total < 500.0 { 64 } else { 128 };
        let vk = ((total - ak as f64) * 0.96).round();
        if vk < 90.0 {
            return None;
        }
        let th = if vk < 700.0 { 480 } else if vk < 1800.0 { 720 } else if vk < 4500.0 { 1080 } else { u32::MAX };
        let tope = fps.unwrap_or(if vk < 2000.0 { 30.0 } else { f64::MAX });
        Some(Plan { ak, vk, alto: i.h.min(th), fps: (i.fps > tope + 1.0).then_some(tope) })
    }

    /// Bytes que saldrán, más o menos.
    pub fn peso(&self, dur: f64) -> f64 {
        (self.vk + self.ak as f64) * 125.0 * dur
    }
}

/// Lo que se busca y lo que no se puede pasar, en bytes. Se apunta más abajo: hay que caber sí o sí.
fn margen(mb: f64) -> (f64, f64) {
    (mb * 0.9 * MIB, mb * 0.95 * MIB)
}

fn cabe_tal_cual(i: &Info, dur: f64, mb: f64) -> bool {
    i.size as f64 * dur / i.dur.max(0.1) < margen(mb).1 * 0.97
}

/// Si el recorte va a comprimirse y el video pasa de 30 fps: a cuántos bajarlo, y cómo queda manteniéndolos y bajándolos.
pub fn opciones_fps(i: &Info, dur: f64, mb: f64) -> Option<(f64, Plan, Plan)> {
    if i.fps <= 31.0 || dur <= 0.09 || cabe_tal_cual(i, dur, mb) {
        return None;
    }
    let baja = if i.fps > 61.0 { 60.0 } else { 30.0 };
    let meta = margen(mb).0;
    Some((baja, Plan::nuevo(i, dur, meta, Some(i.fps))?, Plan::nuevo(i, dur, meta, Some(baja))?))
}

struct Tarea<'a> {
    ff: &'a Path,
    ctl: &'a Control,
    dur: f64,
    avisa: &'a dyn Fn(&str, f32),
}

impl Tarea<'_> {
    /// Ejecuta FFmpeg y avisa del avance; `desde` y `parte` sitúan este paso en el total.
    fn correr(&self, paso: &str, desde: f32, parte: f32, args: &[String]) -> Result<(), String> {
        if self.ctl.esta_cancelado() {
            return Err("Cancelado.".into());
        }
        (self.avisa)(paso, desde * 100.0);
        let mut h = orden(self.ff)
            .args(["-hide_banner", "-y", "-nostats", "-loglevel", "error", "-progress", "pipe:1"])
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("No pude abrir FFmpeg: {e}"))?;
        crate::atar(&h);
        let salida = h.stdout.take().unwrap();
        let mut errores = h.stderr.take().unwrap();
        let hilo = std::thread::spawn(move || {
            let mut v = Vec::new();
            let _ = errores.read_to_end(&mut v);
            String::from_utf8_lossy(&v).trim().to_string()
        });
        *self.ctl.hijo.lock().unwrap() = Some(h);
        // Si se canceló justo antes de guardar el proceso, nadie más lo pararía.
        if self.ctl.esta_cancelado() {
            self.ctl.cancelar();
        }
        for l in BufReader::new(salida).lines().map_while(Result::ok) {
            if let Some(us) = l.strip_prefix("out_time_us=").and_then(|v| v.parse::<f64>().ok()) {
                let f = (us / 1e6 / self.dur.max(0.1)).clamp(0.0, 1.0) as f32;
                (self.avisa)(paso, (desde + parte * f) * 100.0);
            }
        }
        let mut h = self.ctl.hijo.lock().unwrap().take().unwrap();
        let bien = h.wait().map(|s| s.success()).unwrap_or(false);
        let e = hilo.join().unwrap_or_default();
        if self.ctl.esta_cancelado() {
            return Err("Cancelado.".into());
        }
        if bien {
            Ok(())
        } else {
            Err(format!("FFmpeg falló: {}", e.lines().last().unwrap_or("sin detalles")))
        }
    }
}

fn v(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

fn pesa(p: &Path) -> f64 {
    std::fs::metadata(p).map(|m| m.len() as f64).unwrap_or(0.0)
}

/// Borra los registros que dejó una compresión cortada a medias (cierre forzado, apagón).
pub fn limpia() {
    for e in std::fs::read_dir(std::env::temp_dir()).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        // Los de hace menos de un día pueden ser de otra ventana que sigue trabajando.
        let viejo = e.metadata().ok().and_then(|m| m.modified().ok()?.elapsed().ok()).is_some_and(|t| t.as_secs() > 86400);
        if viejo && n.starts_with("recortador-") && n.contains("-0.log") {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

pub fn exportar(ff: &Path, p: &Pedido, ctl: &Control, avisa: &dyn Fn(&str, f32)) -> Result<(PathBuf, u64), String> {
    exportar_en(ff, p, ctl, avisa, &carpeta_de(&p.info.path))
}

pub fn exportar_en(ff: &Path, p: &Pedido, ctl: &Control, avisa: &dyn Fn(&str, f32), dir: &Path) -> Result<(PathBuf, u64), String> {
    let i = &p.info;
    let (a, b) = if matches!(p.modo, Modo::Completo | Modo::Mp4) { (0.0, i.dur) } else { (p.a.max(0.0), p.b.min(i.dur)) };
    if b - a <= 0.09 {
        return Err("El final tiene que ir después del inicio.".into());
    }
    std::fs::create_dir_all(dir).map_err(|e| format!("No pude crear la carpeta de clips: {e}"))?;
    let base = i.path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ext = i.path.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or_default();
    let out = match p.modo {
        Modo::Original => {
            let e = if [".mkv", ".mov", ".webm"].contains(&ext.as_str()) { ext.as_str() } else { ".mp4" };
            libre(dir, &format!("{base}_recorte"), e)
        }
        Modo::Peso if p.mb == 10.0 => libre(dir, &format!("{base}_discord"), ".mp4"),
        Modo::Peso => libre(dir, &format!("{base}_{}MB", p.mb), ".mp4"),
        Modo::Mp4 => libre(dir, &base, ".mp4"),
        Modo::Completo => libre(dir, &format!("{base}_comprimido"), ".mp4"),
    };
    // Reserva el nombre y avisa claro si ahí no se puede escribir.
    std::fs::File::create_new(&out).map_err(|e| format!("No puedo guardar en la carpeta del video ({}): {e}", dir.display()))?;
    let registro = std::env::temp_dir().join(format!("recortador-{}-{:p}", std::process::id(), ctl));
    let r = trabajar(&Tarea { ff, ctl, dur: b - a, avisa }, p, a, &out, &registro);
    // Los registros de las dos pasadas ya no sirven.
    for s in ["-0.log", "-0.log.mbtree", "-0.log.temp", "-0.log.mbtree.temp"] {
        let _ = std::fs::remove_file(format!("{}{s}", registro.display()));
    }
    match r {
        Ok(()) => Ok((out.clone(), pesa(&out) as u64)),
        Err(e) => {
            // Un video a medias no se puede usar.
            let _ = std::fs::remove_file(&out);
            Err(e)
        }
    }
}

fn trabajar(t: &Tarea, p: &Pedido, a: f64, out: &Path, registro: &Path) -> Result<(), String> {
    let i = &p.info;
    let salida = out.to_string_lossy().into_owned();
    let entrada = || {
        let mut e = v(&["-ss", &format!("{a:.3}"), "-t", &format!("{:.3}", t.dur), "-i"]);
        e.push(i.path.to_string_lossy().into_owned());
        e
    };
    let con = |partes: &[&[String]]| -> Vec<String> { partes.concat() };
    let copia = v(&["-map", "0:v:0?", "-map", "0:a?", "-c", "copy", "-avoid_negative_ts", "make_zero"]);
    let rapido = v(&["-movflags", "+faststart"]);
    let fin = [salida.clone()];
    let mezcla = if i.audio >= 2 {
        let pistas: String = (0..i.audio).map(|n| format!("[0:a:{n}]")).collect();
        format!("{pistas}amix=inputs={}:duration=longest:normalize=0[a]", i.audio)
    } else {
        String::new()
    };
    let (meta, limite) = match p.modo {
        Modo::Peso => margen(p.mb),
        _ => (p.mb.max(1.0) * 0.95 * MIB, p.mb.max(1.0) * 0.95 * 1.03 * MIB),
    };
    let estimado = i.size as f64 * t.dur / i.dur.max(0.1);

    if p.modo == Modo::Mp4 {
        return a_mp4(t, i, &fin);
    }
    if p.modo == Modo::Original {
        return t.correr("Recortando sin perder calidad…", 0.0, 1.0, &con(&[&entrada(), &copia, &fin]));
    }
    if p.modo == Modo::Peso && cabe_tal_cual(i, t.dur, p.mb) {
        let paso = "Recortando sin perder calidad…";
        if i.audio >= 2 {
            // Discord solo reproduce la primera pista: juego y micrófono van juntos.
            let m = v(&["-filter_complex", &mezcla, "-map", "0:v:0", "-map", "[a]", "-c:v", "copy", "-c:a", "aac", "-b:a", "160k", "-avoid_negative_ts", "make_zero"]);
            t.correr(paso, 0.0, 1.0, &con(&[&entrada(), &m, &rapido, &fin]))?;
        } else {
            t.correr(paso, 0.0, 1.0, &con(&[&entrada(), &copia, &rapido, &fin]))?;
        }
        if pesa(out) <= limite {
            return Ok(());
        }
    }

    let filtro = |vf: &str, audio: bool| {
        let mut f = format!("[0:v:0]{vf}[v]");
        if audio && i.audio >= 2 {
            f += &format!(";{mezcla}");
        }
        let mut r = v(&["-filter_complex", &f, "-map", "[v]"]);
        if audio && i.audio >= 1 {
            r.extend(v(&["-map", if i.audio >= 2 { "[a]" } else { "0:a:0" }]));
        }
        r
    };
    let sonido = |k: u32| if i.audio >= 1 { v(&["-c:a", "aac", "-b:a", &format!("{k}k")]) } else { v(&["-an"]) };
    let yuv = v(&["-pix_fmt", "yuv420p"]);

    if p.modo == Modo::Completo && estimado <= meta {
        // Ya pesa menos de lo pedido: se achica más con calidad constante.
        let vf = if i.h > 1080 { "scale=-2:1080" } else { "null" };
        // Con la tarjeta no hay calidad constante fiable: se baja a seis décimas de lo que ya pesa.
        let k = (i.size as f64 * 8.0 / 1000.0 / i.dur.max(0.1) * 0.6 - 128.0).max(300.0).round();
        let mut r = Err(String::new());
        for c in if p.gpu { &Cod::TODOS[..] } else { &Cod::TODOS[2..] } {
            let args = if *c == Cod::X264 { v(&["-c:v", "libx264", "-preset", "fast", "-crf", "27", "-pix_fmt", "yuv420p"]) } else { c.args(k) };
            r = t.correr("Comprimiendo…", 0.0, 1.0, &con(&[&entrada(), &filtro(vf, true), &args, &sonido(128), &rapido, &fin]));
            if r.is_ok() || t.ctl.esta_cancelado() {
                break;
            }
        }
        return r;
    }
    let Some(plan) = Plan::nuevo(i, t.dur, meta, p.fps) else {
        return Err("El clip es demasiado largo para que entre en ese peso con calidad decente. Recórtalo más corto o sube los MB.".into());
    };
    let (ak, mut vk) = (plan.ak, plan.vk);
    let mut f = Vec::new();
    if i.h > plan.alto {
        f.push(format!("scale=-2:{}", plan.alto));
    }
    if let Some(n) = plan.fps {
        f.push(format!("fps={n}"));
    }
    let vf = if f.is_empty() { "null".to_string() } else { f.join(",") };

    let mut cods = if p.gpu { &Cod::TODOS[..] } else { &Cod::TODOS[2..] };
    if !p.gpu {
        primera(t, &con, &entrada(), &filtro(&vf, false), &yuv, vk, registro)?;
    }
    let mut intento = 0;
    loop {
        let cod = cods[0];
        intento += 1;
        let paso = match (intento > 1, cod) {
            (true, _) => "Se pasó un poco, reintentando más chico…",
            (_, Cod::X264) => "Comprimiendo (paso 2 de 2)…",
            _ => "Comprimiendo con la tarjeta gráfica…",
        };
        let (c, desde, parte) = if cod == Cod::X264 {
            (v(&["-c:v", "libx264", "-preset", "fast", "-b:v", &format!("{vk}k"), "-pass", "2", "-passlogfile", &registro.to_string_lossy(), "-pix_fmt", "yuv420p"]), 0.5, 0.5)
        } else {
            (cod.args(vk), 0.0, 1.0)
        };
        let r = t.correr(paso, desde, parte, &con(&[&entrada(), &filtro(&vf, true), &c, &sonido(ak), &rapido, &fin]));
        if let Err(e) = r {
            if cods.len() > 1 && !t.ctl.esta_cancelado() {
                // Esta vía no va con este controlador: se prueba la siguiente.
                cods = &cods[1..];
                intento = 0;
                if cods[0] == Cod::X264 {
                    primera(t, &con, &entrada(), &filtro(&vf, false), &yuv, vk, registro)?;
                }
                continue;
            }
            return Err(e);
        }
        let s = pesa(out);
        if s <= limite {
            return Ok(());
        }
        if intento >= 4 {
            return Err("No logré que entrara en ese peso. Recórtalo más corto o sube los MB.".into());
        }
        vk = (vk * meta / s * 0.93).floor().max(40.0);
    }
}

/// Cambia el envoltorio a MP4 con todas sus pistas. Solo recodifica lo que el MP4 no admite bien.
fn a_mp4(t: &Tarea, i: &Info, fin: &[String]) -> Result<(), String> {
    let copia = ["h264", "hevc", "av1", "vp9", "mpeg4"].contains(&i.vcodec.as_str());
    let mut intentos = vec![(copia, i.audio_mp4), (copia, false), (false, false)];
    intentos.dedup();
    let mut r = Err(String::new());
    for (video, audio) in intentos {
        // Sin -ss ni -t: tiene que salir hasta el último fotograma.
        let mut a = v(&["-i", &i.path.to_string_lossy(), "-map", "0:v:0", "-map", "0:a?"]);
        a.extend(if video { v(&["-c:v", "copy"]) } else { v(&["-c:v", "libx264", "-preset", "fast", "-crf", "18", "-pix_fmt", "yuv420p"]) });
        if video && i.vcodec == "hevc" {
            a.extend(v(&["-tag:v", "hvc1"]));
        }
        a.extend(if audio { v(&["-c:a", "copy"]) } else { v(&["-c:a", "aac", "-b:a", "192k"]) });
        // Obliga a escribir el archivo dos veces: solo compensa en los que se van a compartir.
        if (i.size as f64) < 1024.0 * MIB {
            a.extend(v(&["-movflags", "+faststart"]));
        }
        a.extend_from_slice(fin);
        r = t.correr(if video { "Convirtiendo a MP4 sin perder calidad…" } else { "Convirtiendo a MP4…" }, 0.0, 1.0, &a);
        if r.is_ok() || t.ctl.esta_cancelado() {
            break;
        }
    }
    r
}

/// Con qué se comprime, de más rápido a más compatible.
#[derive(Clone, Copy, PartialEq)]
enum Cod {
    /// NVIDIA directo; pide un controlador reciente.
    Nvenc,
    /// La tarjeta a través de Windows: vale para NVIDIA, AMD e Intel.
    Windows,
    /// El procesador, en dos pasadas. El que mejor se ve con el mismo peso.
    X264,
}

impl Cod {
    const TODOS: [Cod; 3] = [Cod::Nvenc, Cod::Windows, Cod::X264];

    fn args(self, k: f64) -> Vec<String> {
        match self {
            // Sin margen por encima: con pesos bajos se pasaba un 23 % y había que comprimir dos veces.
            Cod::Nvenc => v(&["-c:v", "h264_nvenc", "-preset", "p4", "-tune", "hq", "-rc", "vbr", "-spatial-aq", "1", "-temporal-aq", "1",
                "-b:v", &format!("{k}k"), "-maxrate", &format!("{k}k"), "-bufsize", &format!("{k}k"), "-pix_fmt", "yuv420p"]),
            // Suele pasarse cerca de un 9 %: se le pide un poco menos para no repetir.
            _ => v(&["-c:v", "h264_mf", "-hw_encoding", "1", "-rate_control", "u_vbr", "-b:v", &format!("{}k", (k * 0.92).round()), "-pix_fmt", "nv12"]),
        }
    }
}

fn primera(t: &Tarea, con: &dyn Fn(&[&[String]]) -> Vec<String>, entrada: &[String], filtro: &[String], yuv: &[String], vk: f64, registro: &Path) -> Result<(), String> {
    let c = v(&["-c:v", "libx264", "-preset", "fast", "-b:v", &format!("{vk}k"), "-pass", "1", "-passlogfile", &registro.to_string_lossy()]);
    t.correr("Analizando el video (paso 1 de 2)…", 0.0, 0.5, &con(&[entrada, filtro, &c, yuv, &v(&["-an", "-f", "null", "NUL"])]))
}

/// Un fotograma en BGRA, para los formatos que Windows no sabe reproducir.
pub fn fotograma(ff: &Path, i: &Info, t: f64) -> Option<(u32, u32, Vec<u8>)> {
    if i.w == 0 || i.h == 0 {
        return None;
    }
    let w = i.w.min(1280) & !1;
    let h = ((i.h as f64 * w as f64 / i.w as f64) as u32).max(2) & !1;
    let o = orden(ff)
        .args(["-loglevel", "error", "-ss", &format!("{t:.3}"), "-i"])
        .arg(&i.path)
        .args(["-map", "0:v:0", "-frames:v", "1", "-vf", &format!("scale={w}:{h}"), "-pix_fmt", "bgra", "-f", "rawvideo", "pipe:1"])
        .output()
        .ok()?;
    (o.stdout.len() == (w * h * 4) as usize).then_some((w, h, o.stdout))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn tiempos() {
        assert_eq!(tiempo("1:02:03.5"), Some(3723.5));
        assert_eq!(tiempo("62:03"), Some(3723.0));
        assert_eq!(tiempo(" 5,5 "), Some(5.5));
        assert_eq!(tiempo("abc"), None);
        assert_eq!(tiempo(""), None);
        assert_eq!(tiempo("-3"), None);
    }

    #[test]
    fn lee_lo_que_cuenta_ffmpeg() {
        let t = "  Duration: 03:15:28.96, start: 0.000000, bitrate: 7172 kb/s\n  Stream #0:0: Video: h264 (High) (avc1 / 0x31637661), yuv420p(tv, bt709, progressive), 1920x1080 [SAR 1:1 DAR 16:9], 120 fps, 120 tbr, 1k tbn (default)\n  Stream #0:1: Audio: aac (LC), 48000 Hz, stereo\n  Stream #0:2: Audio: aac (LC), 48000 Hz, stereo\n";
        let i = interpretar(t, Info::default()).unwrap();
        assert_eq!((i.w, i.h, i.fps, i.audio), (1920, 1080, 120.0, 2));
        assert!((i.dur - 11728.96).abs() < 0.001);
        assert_eq!((i.vcodec.as_str(), i.audio_mp4), ("h264", true));
        assert!(!interpretar("Stream #0:0: Video: vp8, yuv420p\nStream #0:1: Audio: opus, 48000 Hz", Info::default()).unwrap().audio_mp4);
        assert!(interpretar("Stream #0:0: Audio: mp3", Info::default()).is_err());
    }
}
