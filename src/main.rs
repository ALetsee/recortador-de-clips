#![windows_subsystem = "windows"]
#![allow(static_mut_refs)]
//! Recortador de Clips: abre el video donde está, sin subirlo ni copiarlo.

mod actualizar;
mod lienzo;
mod motor;
mod video;

use lienzo::{Al, Lienzo, L, R};
use motor::{Control, Info, Modo, Pedido, MIB};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::Instant;
use video::{Player, WM_VIDEO};
use windows::core::{w, Result, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::{CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_MSG: u32 = WM_APP + 2;
const WM_ELEGIR: u32 = WM_APP + 3;
const WM_TOQUE: u32 = WM_APP + 4;

const TXT: u32 = 0xe9edf7;
const MUT: u32 = 0x9aa6c2;
const DIM: u32 = 0x7d88a3;
const FONDO: u32 = 0x0a1226;
const LUNA: u32 = 0xcfd8ec;
const TINTA: u32 = 0x0b1122;
const OK: u32 = 0x7fcf9e;
const AVISO: u32 = 0xe9c27a;
const MAL: u32 = 0xf08a8a;

mod ic {
    pub const ABRIR: &str = "\u{E898}";
    pub const COMPRIMIR: &str = "\u{E73F}";
    pub const VARIOS: &str = "\u{E81E}";
    pub const CORTAR: &str = "\u{E8C6}";
    pub const GUARDAR: &str = "\u{E74E}";
    pub const PLAY: &str = "\u{E768}";
    pub const PAUSA: &str = "\u{E769}";
    pub const COPIAR: &str = "\u{E8C8}";
    pub const CARPETA: &str = "\u{E8B7}";
    pub const VOLUMEN: &str = "\u{E767}";
    pub const MUDO: &str = "\u{E74F}";
    pub const COMPLETA: &str = "\u{E740}";
    pub const CONVERTIR: &str = "\u{E8AB}";
    pub const DESDE: &str = "\u{E892}";
    pub const CERRAR: &str = "\u{E711}";
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Campo {
    Ini,
    Fin,
    Ir,
    Mb,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Act {
    Abrir,
    AbrirComprimir,
    AbrirVarios,
    AbrirMkv,
    Salto(i32),
    Paso,
    Play,
    MarcaIni,
    MarcaFin,
    VerRecorte,
    Linea,
    Zoom(i32),
    Mudo,
    Volumen,
    Velocidad,
    Completa,
    Campo(Campo),
    Exportar(Modo),
    /// Recortar al peso con esos fps como mucho.
    Fps(u32),
    NoFps,
    Cancelar,
    Copiar,
    Mostrar,
    VerVideo,
    Carpeta,
}

#[derive(Clone, Copy, PartialEq)]
enum Vista {
    Inicio,
    Editor,
    Lote,
}

#[derive(Clone, Copy, PartialEq)]
enum Tirar {
    Ini,
    Fin,
    Cabeza,
    Volumen,
}

enum Msg {
    Info(u32, std::result::Result<Info, String>),
    Foto(u32, Option<(u32, u32, Vec<u8>)>),
    Avance(usize, String, f32),
    Fin(usize, std::result::Result<(PathBuf, u64), String>),
    FinLote,
    /// Quedó puesta esa versión nueva.
    Nueva(String),
}

enum Estado {
    Espera,
    Va(f32),
    Hecho(u64),
    Fallo,
}

struct Fila {
    nombre: String,
    antes: u64,
    texto: String,
    estado: Estado,
}

struct Trabajo {
    paso: String,
    pct: f32,
    ctl: Arc<Control>,
    desde: Instant,
}

struct App {
    hwnd: HWND,
    vhwnd: HWND,
    f2d: ID2D1Factory,
    dw: IDWriteFactory,
    lz: Option<Lienzo>,
    dpi: f32,
    zonas: Vec<(R, Act, bool)>,
    encima: Option<Act>,
    pulsado: Option<Act>,
    raton: (f32, f32),
    vista: Vista,
    ff: Option<PathBuf>,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    // Clip abierto
    turno: u32,
    clip: Option<Info>,
    archivo: Option<PathBuf>,
    /// Donde está el video abierto, que es donde se guardan sus clips.
    carpeta: Option<PathBuf>,
    error: Option<String>,
    comprimir_al_abrir: bool,
    dur: f64,
    a: f64,
    b: f64,
    v0: f64,
    v1: f64,
    r_linea: R,
    r_vol: R,
    r_video: R,
    tirar: Option<Tirar>,
    // Reproductor
    player: Option<Player>,
    se_ve: bool,
    viendo: bool,
    /// Segundos que saltan los botones de atrás y adelante.
    salto: i32,
    vol: f64,
    mudo: bool,
    vel: f64,
    completa: Option<WINDOWPLACEMENT>,
    // Sin reproductor: fotogramas sueltos
    foto: Option<ID2D1Bitmap>,
    foto_datos: Option<(u32, u32, Vec<u8>)>,
    foto_t: f64,
    foto_en_curso: bool,
    foto_otra: bool,
    // Texto que se está escribiendo
    campo: Option<Campo>,
    texto: String,
    cursor: usize,
    todo: bool,
    // Exportar
    mb: f64,
    nueva: Option<String>,
    /// Falta que elija si mantiene los fps o los baja.
    pregunta: bool,
    trabajo: Option<Trabajo>,
    hecho: Option<std::result::Result<(PathBuf, u64), String>>,
    copiado: Option<Instant>,
    filas: Vec<Fila>,
    baja: f32,
    en_lote: bool,
    /// Lo que se está haciendo (o se hizo) es pasar a MP4, no comprimir.
    a_mp4: bool,
}

static mut APP: Option<App> = None;

fn app() -> Option<&'static mut App> {
    // Solo la toca el hilo de la ventana.
    unsafe { APP.as_mut() }
}

fn mb(b: f64) -> String {
    if b >= 1024.0 * MIB {
        format!("{:.2} GB", b / 1024.0 / MIB)
    } else {
        format!("{:.2} MB", b / MIB)
    }
}

fn reloj(t: f64) -> String {
    let d = (t.max(0.0) * 10.0).round() as u64;
    let (h, m, s) = (d / 36000, d / 600 % 60, d % 600);
    if h > 0 {
        format!("{h}:{m:02}:{:02}.{}", s / 10, s % 10)
    } else {
        format!("{m}:{:02}.{}", s / 10, s % 10)
    }
}

fn numero(n: f64) -> String {
    format!("{}", (n * 100.0).round() / 100.0)
}

fn ajustes() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name("ajustes.ini"))
}

fn es_video(p: &Path) -> bool {
    let e = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    ["mkv", "mp4", "mov", "webm", "avi", "m4v", "ts", "flv", "wmv", "mpg", "mpeg", "m2ts", "3gp"].contains(&e.as_str())
}

impl App {
    fn repinta(&self) {
        unsafe { let _ = InvalidateRect(self.hwnd, None, false); }
    }

    fn tam(&self) -> (f32, f32) {
        let mut r = RECT::default();
        unsafe { let _ = GetClientRect(self.hwnd, &mut r); }
        (r.right as f32 * 96.0 / self.dpi, r.bottom as f32 * 96.0 / self.dpi)
    }

    fn ocupado(&self) -> bool {
        self.trabajo.is_some()
    }

    /// El temporizador corre solo mientras algo se mueve.
    fn ritmo(&self) {
        unsafe {
            let anda = self.se_ve && self.player.as_ref().is_some_and(|p| !p.pausado());
            let ms = if anda || self.tirar.is_some() || self.ocupado() || self.copiado.is_some() {
                33
            } else {
                KillTimer(self.hwnd, 1).ok();
                return;
            };
            SetTimer(self.hwnd, 1, ms, None);
        }
    }

    // ---------- abrir ----------

    fn abrir(&mut self, p: PathBuf, comprimir: bool) {
        if self.ocupado() {
            return;
        }
        self.turno += 1;
        self.vista = Vista::Editor;
        self.clip = None;
        self.error = None;
        self.pregunta = false;
        self.hecho = None;
        self.comprimir_al_abrir = comprimir;
        (self.dur, self.a, self.b, self.v0, self.v1) = (0.0, 0.0, 0.0, 0.0, 0.0);
        self.viendo = false;
        self.campo = None;
        self.foto = None;
        self.foto_datos = None;
        self.foto_en_curso = false;
        self.foto_otra = false;
        self.foto_t = 0.0;
        self.se_ve = false;
        if self.player.is_none() {
            self.player = unsafe { Player::new(self.vhwnd, self.hwnd).ok() };
        }
        if let Some(pl) = &mut self.player {
            if pl.abrir(&p).is_ok() {
                self.se_ve = true;
                pl.volumen(self.vol, self.mudo);
                pl.velocidad(self.vel);
            }
        }
        self.carpeta = Some(motor::carpeta_de(&p));
        self.archivo = Some(p.clone());
        match self.ff.clone() {
            Some(ff) => {
                let (tx, h, n) = (self.tx.clone(), self.hwnd.0 as isize, self.turno);
                std::thread::spawn(move || {
                    let _ = tx.send(Msg::Info(n, motor::leer(&ff, &p)));
                    despierta(h);
                });
            }
            None => self.error = Some("Falta ffmpeg.exe junto al programa: sin él no se puede exportar.".into()),
        }
        self.colocar();
        self.ritmo();
        self.repinta();
    }

    fn con_duracion(&mut self, d: f64) {
        if d > 0.0 && (self.dur - d).abs() > 0.001 {
            let entero = self.b == 0.0 || self.b >= self.dur;
            self.dur = d;
            if entero || self.b > d {
                self.b = d;
            }
            (self.v0, self.v1) = (0.0, d);
        }
    }

    fn lote(&mut self, archivos: Vec<PathBuf>, modo: Modo) {
        let Some(ff) = self.ff.clone() else {
            self.error = Some("Falta ffmpeg.exe junto al programa.".into());
            return self.repinta();
        };
        if self.ocupado() || archivos.is_empty() {
            return;
        }
        self.parar();
        self.carpeta = Some(motor::carpeta_de(&archivos[0]));
        self.vista = Vista::Lote;
        self.pregunta = false;
        self.baja = 0.0;
        self.filas = archivos
            .iter()
            .map(|p| {
                let antes = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
                Fila { nombre: p.file_name().unwrap_or_default().to_string_lossy().into(), antes, texto: format!("En espera · {}", mb(antes as f64)), estado: Estado::Espera }
            })
            .collect();
        let ctl = Arc::new(Control::default());
        self.trabajo = Some(Trabajo { paso: String::new(), pct: 0.0, ctl: ctl.clone(), desde: Instant::now() });
        self.en_lote = true;
        self.a_mp4 = modo == Modo::Mp4;
        let (tx, h, meta) = (self.tx.clone(), self.hwnd.0 as isize, self.mb);
        std::thread::spawn(move || {
            for (n, p) in archivos.iter().enumerate() {
                let avisa = |s: &str, x: f32| {
                    let _ = tx.send(Msg::Avance(n, s.into(), x));
                    despierta(h);
                };
                let r = if ctl.esta_cancelado() {
                    Err("Cancelado.".to_string())
                } else {
                    motor::leer(&ff, p).and_then(|info| {
                        let b = info.dur;
                        motor::exportar(&ff, &Pedido { info, a: 0.0, b, modo, mb: meta, fps: None, gpu: true }, &ctl, &avisa)
                    })
                };
                let _ = tx.send(Msg::Fin(n, r));
                despierta(h);
            }
            let _ = tx.send(Msg::FinLote);
            despierta(h);
        });
        self.colocar();
        self.ritmo();
        self.repinta();
    }

    /// Mantener o bajar los fps, si con este recorte hay algo que elegir.
    fn opciones_fps(&self) -> Option<(f64, motor::Plan, motor::Plan)> {
        motor::opciones_fps(self.clip.as_ref()?, self.b.min(self.dur) - self.a.max(0.0), self.mb)
    }

    fn exportar(&mut self, modo: Modo, fps: Option<f64>) {
        let (Some(ff), Some(info), false) = (self.ff.clone(), self.clip.clone(), self.ocupado()) else { return };
        self.parar();
        self.hecho = None;
        self.pregunta = false;
        let ctl = Arc::new(Control::default());
        self.trabajo = Some(Trabajo { paso: "Empezando…".into(), pct: 0.0, ctl: ctl.clone(), desde: Instant::now() });
        self.en_lote = false;
        self.a_mp4 = modo == Modo::Mp4;
        let p = Pedido { info, a: self.a, b: self.b, modo, mb: self.mb, fps, gpu: true };
        let (tx, h) = (self.tx.clone(), self.hwnd.0 as isize);
        std::thread::spawn(move || {
            let avisa = |s: &str, x: f32| {
                let _ = tx.send(Msg::Avance(0, s.into(), x));
                despierta(h);
            };
            let r = motor::exportar(&ff, &p, &ctl, &avisa);
            let _ = tx.send(Msg::Fin(0, r));
            despierta(h);
        });
        self.ritmo();
        self.repinta();
    }

    fn mensajes(&mut self) {
        while let Ok(m) = self.rx.try_recv() {
            match m {
                Msg::Info(n, r) if n == self.turno => match r {
                    Ok(mut i) => {
                        if i.dur <= 0.0 {
                            i.dur = self.player.as_ref().map(|p| p.duracion()).unwrap_or(0.0);
                        }
                        self.con_duracion(i.dur);
                        self.clip = Some(i);
                        if !self.se_ve {
                            self.pedir_foto();
                        }
                        if std::mem::take(&mut self.comprimir_al_abrir) {
                            self.exportar(Modo::Completo, None);
                        }
                    }
                    Err(e) => self.error = Some(e),
                },
                Msg::Foto(n, f) if n == self.turno => {
                    self.foto_en_curso = false;
                    if f.is_some() {
                        self.foto_datos = f;
                        self.foto = None;
                    }
                    if std::mem::take(&mut self.foto_otra) {
                        self.pedir_foto();
                    }
                }
                Msg::Avance(n, s, x) => {
                    if self.en_lote {
                        if let Some(f) = self.filas.get_mut(n) {
                            f.texto = format!("{} {x:.0}%", if self.a_mp4 { "Convirtiendo" } else { "Comprimiendo" });
                            f.estado = Estado::Va(x / 100.0);
                        }
                    } else if let Some(t) = &mut self.trabajo {
                        (t.paso, t.pct) = (s, x);
                    }
                }
                Msg::Fin(n, r) => {
                    if self.en_lote {
                        if let Some(f) = self.filas.get_mut(n) {
                            match r {
                                Ok((_, s)) => {
                                    f.texto = format!("{}  →  {}", mb(f.antes as f64), mb(s as f64));
                                    f.estado = Estado::Hecho(s);
                                }
                                Err(e) => {
                                    f.texto = e;
                                    f.estado = Estado::Fallo;
                                }
                            }
                        }
                    } else {
                        self.trabajo = None;
                        self.hecho = Some(r);
                    }
                }
                Msg::FinLote => self.trabajo = None,
                Msg::Nueva(v) => self.nueva = Some(v),
                _ => {}
            }
        }
        self.ritmo();
        self.repinta();
    }

    // ---------- reproducir ----------

    fn pos(&self) -> f64 {
        match &self.player {
            Some(p) if self.se_ve => p.pos().min(self.dur.max(0.0)),
            _ => self.foto_t,
        }
    }

    fn ir(&mut self, t: f64) {
        let t = t.clamp(0.0, (self.dur - 0.01).max(0.0));
        if self.se_ve {
            if let Some(p) = &mut self.player {
                p.ir(t);
            }
        } else {
            self.foto_t = t;
            self.pedir_foto();
        }
        // Con zoom, la vista acompaña a la posición.
        let ancho = self.v1 - self.v0;
        if self.tirar.is_none() && (t < self.v0 || t > self.v1) {
            self.v0 = (t - ancho / 2.0).clamp(0.0, self.dur - ancho);
            self.v1 = self.v0 + ancho;
        }
        self.repinta();
    }

    fn pedir_foto(&mut self) {
        if self.foto_en_curso {
            self.foto_otra = true;
            return;
        }
        let (Some(ff), Some(i)) = (self.ff.clone(), self.clip.clone()) else { return };
        self.foto_en_curso = true;
        let (tx, h, n, t) = (self.tx.clone(), self.hwnd.0 as isize, self.turno, self.foto_t);
        std::thread::spawn(move || {
            let _ = tx.send(Msg::Foto(n, motor::fotograma(&ff, &i, t)));
            despierta(h);
        });
    }

    fn parar(&mut self) {
        self.viendo = false;
        if let Some(p) = &self.player {
            p.pause();
        }
    }

    fn alternar(&mut self) {
        let fin = self.pos() >= self.dur - 0.05;
        match &mut self.player {
            Some(p) if self.se_ve => {
                self.viendo = false;
                if p.pausado() {
                    if fin {
                        p.ir(0.0);
                    }
                    p.play();
                } else {
                    p.pause();
                }
            }
            _ => {}
        }
        self.ritmo();
        self.repinta();
    }

    fn ver_recorte(&mut self) {
        if !self.se_ve {
            return;
        }
        let a = self.a;
        self.ir(a);
        if let Some(p) = &self.player {
            p.play();
            self.viendo = true;
        }
        self.ritmo();
    }

    fn evento_video(&mut self, e: i32) {
        if self.vista != Vista::Editor {
            return;
        }
        if e == MF_MEDIA_ENGINE_EVENT_LOADEDMETADATA.0 {
            let d = self.player.as_ref().map(|p| p.duracion()).unwrap_or(0.0);
            if self.clip.is_none() {
                self.con_duracion(d);
            }
            if let Some(p) = &self.player {
                p.velocidad(self.vel);
                p.ajustar();
            }
        } else if e == MF_MEDIA_ENGINE_EVENT_SEEKED.0 {
            if let Some(p) = &mut self.player {
                p.llegado();
            }
        } else if e == MF_MEDIA_ENGINE_EVENT_ERROR.0 {
            self.se_ve = false;
            self.colocar();
            self.pedir_foto();
        }
        self.ritmo();
        self.repinta();
    }

    fn tic(&mut self) {
        let p = self.pos();
        if self.viendo && p >= self.b {
            self.parar();
        }
        let ancho = self.v1 - self.v0;
        let anda = self.se_ve && self.player.as_ref().is_some_and(|x| !x.pausado());
        if anda && self.tirar.is_none() && p > self.v1 && self.v1 < self.dur {
            self.v0 = p.min(self.dur - ancho);
            self.v1 = self.v0 + ancho;
        }
        if self.copiado.is_some_and(|c| c.elapsed().as_secs_f32() > 2.5) {
            self.copiado = None;
        }
        self.ritmo();
        self.repinta();
    }

    fn pantalla_completa(&mut self) {
        unsafe {
            if let Some(antes) = self.completa.take() {
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, (WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_CLIPCHILDREN).0 as isize);
                let _ = SetWindowPlacement(self.hwnd, &antes);
                let _ = SetWindowPos(self.hwnd, None, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
            } else if self.se_ve && self.vista == Vista::Editor {
                let mut pl = WINDOWPLACEMENT { length: std::mem::size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
                let _ = GetWindowPlacement(self.hwnd, &mut pl);
                self.completa = Some(pl);
                let mut m = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST), &mut m);
                let r = m.rcMonitor;
                SetWindowLongPtrW(self.hwnd, GWL_STYLE, (WS_POPUP | WS_VISIBLE | WS_CLIPCHILDREN).0 as isize);
                let _ = SetWindowPos(self.hwnd, HWND_TOP, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED);
            }
        }
        self.colocar();
        self.ritmo();
        self.repinta();
    }

    /// Pone la imagen del reproductor en su sitio.
    fn colocar(&mut self) {
        let (w, h) = self.tam();
        let ver = self.vista == Vista::Editor && self.se_ve;
        self.r_video = if self.completa.is_some() { R(0.0, 0.0, w, h) } else { self.sitio_video(w, h) };
        let k = self.dpi / 96.0;
        let q = self.r_video;
        unsafe {
            let (x, y) = ((q.0 * k).round() as i32, (q.1 * k).round() as i32);
            let (x1, y1) = (((q.0 + q.2) * k).round() as i32, ((q.1 + q.3) * k).round() as i32);
            let _ = SetWindowPos(self.vhwnd, None, x, y, (x1 - x).max(1), (y1 - y).max(1), SWP_NOZORDER | SWP_NOACTIVATE);
            let _ = ShowWindow(self.vhwnd, if ver { SW_SHOWNA } else { SW_HIDE });
        }
        if ver {
            if let Some(p) = &self.player {
                p.ajustar();
            }
        }
    }

    fn sitio_video(&self, w: f32, h: f32) -> R {
        // Izquierda: video; debajo caben ficha, botones, línea y tiempos.
        R(32.0, 76.0, w - 20.0 - LADO - 16.0 - 44.0, (h - 76.0 - 282.0).max(120.0))
    }

    // ---------- pintar ----------

    fn pintar(&mut self) {
        let (w, h) = self.tam();
        if self.lz.is_none() {
            let mut r = RECT::default();
            unsafe {
                let _ = GetClientRect(self.hwnd, &mut r);
                self.lz = Lienzo::new(&self.f2d, &self.dw, self.hwnd, r.right as u32, r.bottom as u32, self.dpi).ok();
            }
            self.foto = None;
        }
        let Some(l) = self.lz.take() else { return };
        self.zonas.clear();
        unsafe {
            l.rt.BeginDraw();
            if self.completa.is_some() {
                l.rt.Clear(Some(&lienzo::rgba(0, 1.0)));
            } else {
                l.rt.Clear(Some(&lienzo::rgba(FONDO, 1.0)));
                self.cabecera(&l, w);
                match self.vista {
                    Vista::Inicio => self.inicio(&l, w, h),
                    Vista::Editor => self.editor(&l, w, h),
                    Vista::Lote => self.pinta_lote(&l, w, h),
                }
                self.pie(&l, w, h);
            }
            // Si la gráfica se reinicia, se vuelve a crear todo en el próximo dibujo.
            if l.rt.EndDraw(None, None).is_ok() {
                self.lz = Some(l);
            } else {
                self.repinta();
            }
        }
    }

    fn panel(&self, l: &Lienzo, r: R) {
        l.caja(r, 14.0, 0x0a1020, 0.8);
        l.borde(r, 14.0, 0xbecdeb, 0.13, 1.0);
    }

    fn zona(&mut self, r: R, a: Act, activo: bool) -> (bool, bool) {
        self.zonas.push((r, a, activo));
        let hot = activo && self.encima == Some(a) && self.pulsado.is_none_or(|p| p == a);
        (hot, hot && self.pulsado == Some(a))
    }

    fn boton(&mut self, l: &Lienzo, r: R, icono: &str, s: &str, a: Act, activo: bool, fuerte: bool) {
        let (hot, abajo) = self.zona(r, a, activo);
        let r = if abajo { R(r.0, r.1 + 1.0, r.2, r.3) } else { r };
        let o = if activo { 1.0 } else { 0.4 };
        let c = if fuerte {
            let (x, y) = if hot { (0xfffdf4, 0xe2e7f3) } else { (0xf4f1e6, 0xd6dcea) };
            l.degradado(r.d2(), 10.0, &[(0.0, x, o), (1.0, y, o)]);
            TINTA
        } else {
            l.caja(r, 10.0, 0xffffff, if hot { 0.10 } else { 0.045 });
            l.borde(r, 10.0, 0xbecdeb, if hot { 0.4 } else { 0.22 } * o, 1.0);
            TXT
        };
        let o = if fuerte { 1.0 } else { o };
        let letra = if fuerte { L::Fuerte } else { L::Normal };
        if s.is_empty() {
            return l.texto(icono, r, L::Icono, c, o, Al::Cen);
        }
        if icono.is_empty() {
            return l.texto(s, r, letra, c, o, Al::Cen);
        }
        let n = l.ancho(s, letra).min(r.2 - 44.0) + 1.0;
        let x = r.0 + (r.2 - n - 26.0) / 2.0;
        l.texto(icono, R(x, r.1, 20.0, r.3), L::Icono, c, o, Al::Izq);
        l.texto(s, R(x + 26.0, r.1, n, r.3), letra, c, o, Al::Izq);
    }

    /// Casilla donde se escribe.
    fn casilla(&mut self, l: &Lienzo, r: R, c: Campo, valor: &str, letra: L, marco: bool, al: Al) {
        let (hot, _) = self.zona(r, Act::Campo(c), true);
        let escribe = self.campo == Some(c);
        if marco || hot || escribe {
            l.caja(r, 8.0, 0xffffff, 0.05);
            l.borde(r, 8.0, if escribe { LUNA } else { 0xbecdeb }, if escribe { 0.9 } else if hot { 0.4 } else { 0.22 }, if escribe { 1.5 } else { 1.0 });
        }
        let q = R(r.0 + 8.0, r.1, r.2 - 16.0, r.3);
        if !escribe {
            return l.texto(valor, q, letra, TXT, 1.0, al);
        }
        let s = self.texto.clone();
        let n = l.ancho(&s, letra);
        let x = match al {
            Al::Izq => q.0,
            Al::Cen => q.0 + (q.2 - n) / 2.0,
            Al::Der => q.0 + q.2 - n,
        };
        if self.todo && !s.is_empty() {
            l.caja(R(x - 1.0, r.1 + 5.0, n + 2.0, r.3 - 10.0), 3.0, LUNA, 0.3);
        }
        l.texto(&s, R(x, r.1, n + 4.0, r.3), letra, TXT, 1.0, Al::Izq);
        if !self.todo {
            let cx = x + l.ancho(&s[..self.cursor], letra);
            l.linea(cx, r.1 + 7.0, cx, r.1 + r.3 - 7.0, LUNA, 1.0, 1.5);
        }
    }

    fn cabecera(&mut self, l: &Lienzo, w: f32) {
        // Marca: luna y montañas.
        l.circulo(43.0, 27.0, 6.5, 0xf1ede0, 1.0);
        for (x, y, k, c) in [(34.0, 44.0, 12.0, 0x9fb0d8), (45.0, 44.0, 9.0, LUNA)] {
            for n in 0..(k as i32 * 2) {
                let d = n as f32 / 2.0;
                l.linea(x - d, y - k + d * 1.1, x + d, y - k + d * 1.1, c, 1.0, 0.7);
            }
        }
        l.texto("Recortador de Clips", R(64.0, 12.0, 260.0, 42.0), L::Titulo, TXT, 1.0, Al::Izq);
        if self.vista != Vista::Inicio {
            let libre = !self.ocupado();
            self.boton(l, R(w - 20.0 - 156.0, 14.0, 156.0, 38.0), ic::VARIOS, "Varios clips", Act::AbrirVarios, libre, false);
            self.boton(l, R(w - 20.0 - 156.0 * 2.0 - 10.0, 14.0, 156.0, 38.0), ic::CONVERTIR, "MKV a MP4", Act::AbrirMkv, libre, false);
            self.boton(l, R(w - 20.0 - 156.0 * 3.0 - 20.0, 14.0, 156.0, 38.0), ic::ABRIR, "Abrir video", Act::Abrir, libre, false);
        }
    }

    fn pie(&mut self, l: &Lienzo, w: f32, h: f32) {
        let y = h - 40.0;
        let (s, c) = match &self.nueva {
            Some(v) => (format!("Ya se instaló la versión {v}: la verás la próxima vez que abras el programa."), OK),
            None => (format!("Los clips terminados se guardan en la misma carpeta que el video original.  ·  Versión {}", actualizar::VERSION), MUT),
        };
        l.texto(&s, R(24.0, y, w - 220.0, 28.0), L::Chico, c, 1.0, Al::Izq);
        if self.carpeta.is_some() {
            self.boton(l, R(w - 20.0 - 140.0, y, 140.0, 28.0), ic::CARPETA, "Abrir carpeta", Act::Carpeta, true, false);
        }
    }

    fn meta_mb(&mut self, l: &Lienzo, x: f32, y: f32, s: &str) {
        let n = l.ancho(s, L::Normal) + 1.0;
        l.texto(s, R(x, y, n, 34.0), L::Normal, MUT, 1.0, Al::Izq);
        let v = numero(self.mb);
        self.casilla(l, R(x + n + 10.0, y, 70.0, 34.0), Campo::Mb, &v, L::Fuerte, true, Al::Cen);
        l.texto("MB", R(x + n + 88.0, y, 30.0, 34.0), L::Normal, MUT, 1.0, Al::Izq);
    }

    fn inicio(&mut self, l: &Lienzo, w: f32, h: f32) {
        let an = (w - 80.0).min(880.0);
        let r = R((w - an) / 2.0, (h - 280.0) / 2.0, an, 250.0);
        self.panel(l, r);
        l.texto("Arrastra tu video aquí", R(r.0, r.1 + 34.0, r.2, 30.0), L::Grande, TXT, 1.0, Al::Cen);
        l.texto("Se abre al momento, dure lo que dure: no se sube ni se copia.", R(r.0, r.1 + 64.0, r.2, 24.0), L::Normal, MUT, 1.0, Al::Cen);
        let b = (r.2 - 40.0 - 30.0) / 4.0;
        let y = r.1 + 112.0;
        self.boton(l, R(r.0 + 20.0, y, b, 48.0), ic::CORTAR, "Abrir para recortar", Act::Abrir, true, true);
        self.boton(l, R(r.0 + 30.0 + b, y, b, 48.0), ic::COMPRIMIR, "Abrir y comprimir", Act::AbrirComprimir, true, false);
        self.boton(l, R(r.0 + 40.0 + 2.0 * b, y, b, 48.0), ic::VARIOS, "Comprimir varios", Act::AbrirVarios, true, false);
        self.boton(l, R(r.0 + 50.0 + 3.0 * b, y, b, 48.0), ic::CONVERTIR, "MKV a MP4", Act::AbrirMkv, true, false);
        let s = "Peso objetivo al comprimir";
        self.meta_mb(l, r.0 + (r.2 - l.ancho(s, L::Normal) - 118.0) / 2.0, r.1 + 186.0, s);
        if let Some(e) = &self.error {
            l.texto(e, R(r.0, r.1 + r.3 + 10.0, r.2, 24.0), L::Normal, MAL, 1.0, Al::Cen);
        }
    }

    fn editor(&mut self, l: &Lienzo, w: f32, h: f32) {
        let izq = R(20.0, 64.0, w - 40.0 - LADO - 16.0, h - 64.0 - 52.0);
        self.panel(l, izq);
        let v = self.sitio_video(w, h);
        l.caja(v, 6.0, 0, 1.0);
        if !self.se_ve {
            if let (None, Some((fw, fh, d))) = (&self.foto, &self.foto_datos) {
                self.foto = l.imagen(*fw, *fh, d).ok();
            }
            match &self.foto {
                Some(b) => l.poner(b, v),
                None => {
                    let s = self.error.clone().unwrap_or("Cargando la imagen…".into());
                    l.texto(&s, v, L::Normal, MUT, 1.0, Al::Cen);
                }
            }
        }
        let (x, an) = (v.0, v.2);
        let mut y = v.1 + v.3 + 6.0;
        let ficha = match (&self.clip, &self.error, &self.archivo) {
            (_, Some(e), _) => e.clone(),
            (Some(c), _, _) => {
                let mut s = format!("{}  ·  {}  ·  {}  ·  {}×{}  ·  {:.0} fps  ·  {} pista(s) de audio", c.name, mb(c.size as f64), reloj(c.dur), c.w, c.h, c.fps, c.audio);
                if !self.se_ve {
                    s = format!("Windows no reproduce este formato: se ve por fotogramas, pero se recorta igual.  ·  {s}");
                }
                s
            }
            (_, _, Some(p)) => p.file_name().unwrap_or_default().to_string_lossy().into_owned(),
            _ => String::new(),
        };
        l.texto(&ficha, R(x, y, an, 20.0), L::Chico, if self.error.is_some() { MAL } else { MUT }, 1.0, Al::Izq);
        y += 26.0;

        // Reproducir y saltar.
        let hay = self.dur > 0.0;
        let derecha = 178.0;
        let anda = self.se_ve && self.player.as_ref().is_some_and(|p| !p.pausado());
        let hay_clip = self.b - self.a < self.dur - 0.01;
        let s = if self.salto < 60 { format!("{} s", self.salto) } else { format!("{} min", self.salto / 60) };
        self.boton(l, R(x, y, 64.0, 36.0), "", &format!("−{s}"), Act::Salto(-self.salto), hay, false);
        self.boton(l, R(x + 68.0, y, 52.0, 36.0), if anda { ic::PAUSA } else { ic::PLAY }, "", Act::Play, hay && self.se_ve, !hay_clip);
        self.boton(l, R(x + 124.0, y, 64.0, 36.0), "", &format!("+{s}"), Act::Salto(self.salto), hay, false);
        self.boton(l, R(x + 192.0, y, 76.0, 36.0), "", "Salto", Act::Paso, hay, false);
        self.boton(l, R(x + 278.0, y, 190.0, 36.0), ic::DESDE, "Ver clip desde el inicio", Act::VerRecorte, hay && self.se_ve, hay_clip);
        let dx = x + an - derecha + 8.0;
        self.boton(l, R(dx, y, 34.0, 36.0), if self.mudo || self.vol == 0.0 { ic::MUDO } else { ic::VOLUMEN }, "", Act::Mudo, self.se_ve, false);
        self.r_vol = R(dx + 40.0, y, 46.0, 36.0);
        self.zona(self.r_vol, Act::Volumen, self.se_ve);
        let vol = if self.mudo { 0.0 } else { self.vol as f32 };
        let q = self.r_vol;
        l.caja(R(q.0, q.1 + 16.0, q.2, 4.0), 2.0, 0xffffff, 0.15);
        l.caja(R(q.0, q.1 + 16.0, q.2 * vol, 4.0), 2.0, LUNA, 1.0);
        l.circulo(q.0 + q.2 * vol, q.1 + 18.0, 6.0, 0xf1ede0, 1.0);
        self.boton(l, R(dx + 94.0, y, 40.0, 36.0), "", &format!("{}×", self.vel), Act::Velocidad, self.se_ve, false);
        self.boton(l, R(dx + 138.0, y, 32.0, 36.0), ic::COMPLETA, "", Act::Completa, self.se_ve, false);
        y += 46.0;

        // Posición y zoom.
        let t = reloj(self.pos());
        self.casilla(l, R(x, y, 128.0, 30.0), Campo::Ir, &t, L::Cifra, true, Al::Cen);
        l.texto(&format!("de {}    Escribe un minuto para ir ahí", reloj(self.dur)), R(x + 138.0, y, an - 400.0, 30.0), L::Chico, MUT, 1.0, Al::Izq);
        let zoom = self.v1 - self.v0 < self.dur - 0.01;
        let zx = x + an;
        // La rueda del ratón sobre la línea también acerca y aleja.
        let (s, a) = if zoom { ("Ver todo", 0) } else { ("Zoom al recorte", 2) };
        self.boton(l, R(zx - 116.0, y, 116.0, 30.0), "", s, Act::Zoom(a), hay && (zoom || hay_clip), false);
        y += 36.0;
        self.linea(l, R(x + 6.0, y, an - 12.0, 58.0));
        y += 64.0;

        // Inicio, final y duración.
        let (ta, tb, td) = (reloj(self.a), reloj(self.b), reloj(self.b - self.a));
        for (n, (s, t, c, b, act)) in [("Inicio", &ta, Campo::Ini, "Marcar (I)", Act::MarcaIni), ("Final", &tb, Campo::Fin, "Marcar (O)", Act::MarcaFin)].into_iter().enumerate() {
            let x = x + n as f32 * 254.0;
            l.texto(s, R(x, y, 40.0, 34.0), L::Chico, MUT, 1.0, Al::Izq);
            self.casilla(l, R(x + 42.0, y + 2.0, 108.0, 30.0), c, t, L::Cifra, true, Al::Cen);
            self.boton(l, R(x + 154.0, y + 2.0, 88.0, 30.0), "", b, act, hay, false);
        }
        l.texto("Dura", R(x + 508.0, y, 40.0, 34.0), L::Chico, MUT, 1.0, Al::Izq);
        l.texto(&td, R(x + 544.0, y, (an - 544.0).min(110.0), 34.0), L::Cifra, LUNA, 1.0, Al::Izq);
        self.lado(l, R(w - 20.0 - LADO, 64.0, LADO, h - 64.0 - 52.0));
    }

    fn x_de(&self, t: f64) -> f32 {
        let q = self.r_linea;
        q.0 + q.2 * ((t - self.v0) / (self.v1 - self.v0).max(0.001)) as f32
    }
    fn t_de(&self, x: f32) -> f64 {
        let q = self.r_linea;
        self.v0 + (((x - q.0) / q.2) as f64).clamp(0.0, 1.0) * (self.v1 - self.v0)
    }

    fn linea(&mut self, l: &Lienzo, q: R) {
        self.r_linea = q;
        self.zona(R(q.0 - 8.0, q.1, q.2 + 16.0, q.3), Act::Linea, self.dur > 0.0);
        let y = q.1 + 16.0;
        l.caja(R(q.0, y, q.2, 10.0), 5.0, 0xffffff, 0.09);
        if self.dur <= 0.0 {
            return;
        }
        // Marcas de tiempo cada cierto paso «redondo».
        let vista = self.v1 - self.v0;
        let paso = [0.1, 0.5, 1.0, 5.0, 10.0, 30.0, 60.0, 300.0, 600.0, 1800.0, 3600.0, 7200.0, 18000.0]
            .into_iter()
            .find(|p| p / vista * q.2 as f64 > 74.0)
            .unwrap_or(36000.0);
        let mut n = (self.v0 / paso).ceil();
        while n * paso <= self.v1 {
            let x = self.x_de(n * paso);
            l.linea(x, y + 14.0, x, y + 20.0, MUT, 0.5, 1.0);
            let mut s = reloj(n * paso);
            if paso >= 1.0 {
                s.truncate(s.len() - 2);
            }
            if x > q.0 + 16.0 && x < q.0 + q.2 - 22.0 {
                l.texto(&s, R(x - 36.0, y + 21.0, 72.0, 16.0), L::Mini, DIM, 1.0, Al::Cen);
            }
            n += 1.0;
        }
        let (xa, xb) = (self.x_de(self.a), self.x_de(self.b));
        let (ia, ib) = (xa.max(q.0), xb.min(q.0 + q.2));
        if ib > ia {
            l.caja(R(ia, y, ib - ia, 10.0), 4.0, 0xe2e4e6, 1.0);
        }
        let xp = self.x_de(self.pos());
        if xp >= q.0 - 1.0 && xp <= q.0 + q.2 + 1.0 {
            l.linea(xp, q.1 + 1.0, xp, y + 18.0, 0xffffff, 1.0, 2.0);
            l.circulo(xp, q.1 + 3.0, 4.5, 0xffffff, 1.0);
        }
        for x in [xa, xb] {
            if x >= q.0 - 1.0 && x <= q.0 + q.2 + 1.0 {
                l.caja(R(x - 6.0, y - 8.0, 12.0, 26.0), 4.0, 0xf1ede0, 1.0);
                l.linea(x - 2.0, y, x - 2.0, y + 10.0, 0x9aa3b8, 1.0, 1.0);
                l.linea(x + 2.0, y, x + 2.0, y + 10.0, 0x9aa3b8, 1.0, 1.0);
            }
        }
    }

    fn lado(&mut self, l: &Lienzo, r: R) {
        let (x, an) = (r.0 + 16.0, r.2 - 32.0);
        // Peso del recorte
        self.panel(l, R(r.0, r.1, r.2, 166.0));
        l.texto("Peso del recorte", R(x, r.1 + 10.0, an, 20.0), L::ChicoFuerte, MUT, 1.0, Al::Izq);
        let lim = self.mb * MIB;
        let nombre = if self.mb == 10.0 { "Límite de Discord · 10 MB".into() } else { format!("Tu límite · {} MB", numero(self.mb)) };
        if let (Some(c), true) = (&self.clip, self.dur > 0.0) {
            let est = c.size as f64 * (self.b - self.a) / self.dur;
            l.texto(&format!("≈ {}", mb(est)), R(x, r.1 + 30.0, an, 42.0), L::CifraGrande, TXT, 1.0, Al::Izq);
            let (col, s) = if est <= lim * 0.95 {
                (OK, format!("Entra. Te sobran {} y se recorta sin perder calidad.", mb(lim - est)))
            } else if est <= lim {
                (AVISO, "Está justo en el límite: al recortar se comprime un poco para asegurar que entre.".into())
            } else {
                (MAL, format!("Se pasa por {}. Recórtalo más o deja que lo comprima.", mb(est - lim)))
            };
            l.caja(R(x, r.1 + 80.0, an, 8.0), 4.0, 0xffffff, 0.08);
            l.caja(R(x, r.1 + 80.0, (an * (est / lim).min(1.0) as f32).max(8.0), 8.0), 4.0, col, 1.0);
            l.parrafo(&s, R(x, r.1 + 114.0, an, 44.0), L::Chico, col, 1.0, Al::Izq);
        } else {
            l.texto("–", R(x, r.1 + 30.0, an, 42.0), L::CifraGrande, MUT, 1.0, Al::Izq);
        }
        l.texto("0 MB", R(x, r.1 + 91.0, 60.0, 16.0), L::Mini, DIM, 1.0, Al::Izq);
        l.texto(&nombre, R(x, r.1 + 91.0, an, 16.0), L::Mini, DIM, 1.0, Al::Der);

        // Acciones
        let mut y = r.1 + 178.0;
        self.panel(l, R(r.0, y, r.2, 262.0));
        let listo = self.clip.is_some() && self.dur > 0.0 && !self.ocupado();
        y += 12.0;
        self.meta_mb(l, x, y, "Que pese máximo");
        y += 44.0;
        let s = if self.mb == 10.0 { "Recortar para Discord".to_string() } else { format!("Recortar a {} MB", numero(self.mb)) };
        self.boton(l, R(x, y, an, 44.0), ic::CORTAR, &s, Act::Exportar(Modo::Peso), listo, true);
        l.texto("Si se pasa, lo comprime solo para que entre.", R(x, y + 46.0, an, 20.0), L::Chico, MUT, 1.0, Al::Izq);
        y += 74.0;
        self.boton(l, R(x, y, an, 44.0), ic::GUARDAR, "Guardar en calidad original", Act::Exportar(Modo::Original), listo, false);
        l.texto("Sin comprimir y casi al instante.", R(x, y + 46.0, an, 20.0), L::Chico, MUT, 1.0, Al::Izq);
        y += 74.0;
        let m = (an - 8.0) / 2.0;
        self.boton(l, R(x, y, m, 38.0), ic::COMPRIMIR, "Comprimir todo", Act::Exportar(Modo::Completo), listo, false);
        self.boton(l, R(x + m + 8.0, y, m, 38.0), ic::CONVERTIR, "Pasar a MP4", Act::Exportar(Modo::Mp4), listo, false);

        // Progreso o resultado
        let y = r.1 + 452.0;
        let q = R(r.0, y, r.2, (r.1 + r.3 - y).max(150.0));
        if let Some(t) = &self.trabajo {
            let (paso, pct, seg) = (t.paso.clone(), t.pct, t.desde.elapsed().as_secs_f32());
            self.panel(l, q);
            l.parrafo(&paso, R(x, y + 12.0, an - 46.0, 38.0), L::Normal, TXT, 1.0, Al::Izq);
            l.texto(&format!("{pct:.0}%"), R(x, y + 12.0, an, 20.0), L::Fuerte, TXT, 1.0, Al::Der);
            l.caja(R(x, y + 56.0, an, 8.0), 4.0, 0xffffff, 0.08);
            l.caja(R(x, y + 56.0, (an * pct / 100.0).max(8.0), 8.0), 4.0, LUNA, 1.0);
            if pct > 3.0 && seg > 3.0 {
                l.texto(&format!("Faltan unos {}", falta(seg * (100.0 - pct) / pct)), R(x, y + 68.0, an, 20.0), L::Chico, MUT, 1.0, Al::Izq);
            }
            self.boton(l, R(x, y + 98.0, an, 36.0), ic::CERRAR, "Cancelar", Act::Cancelar, true, false);
        } else if let (true, Some((baja, alta, menos)), Some(c)) = (self.pregunta, self.opciones_fps(), &self.clip) {
            let (fps, dur) = (c.fps, self.b.min(self.dur) - self.a.max(0.0));
            self.panel(l, q);
            l.texto("¿A cuántos fps lo quieres?", R(x, y + 8.0, an - 34.0, 24.0), L::Fuerte, TXT, 1.0, Al::Izq);
            self.boton(l, R(x + an - 28.0, y + 8.0, 28.0, 24.0), ic::CERRAR, "", Act::NoFps, true, false);
            let casos = [
                (format!("Mantener {fps:.0} fps"), alta, "más fluido", fps.ceil(), true),
                (format!("Bajar a {baja:.0} fps"), menos, "más nítido", baja, false),
            ];
            for (n, (s, p, nota, tope, fuerte)) in casos.into_iter().enumerate() {
                let y = y + 38.0 + n as f32 * 62.0;
                self.boton(l, R(x, y, an, 36.0), "", &s, Act::Fps(tope as u32), true, fuerte);
                l.texto(&format!("Pesará hasta {}  ·  {}p  ·  {nota}", mb(p.peso(dur)), p.alto), R(x, y + 37.0, an, 20.0), L::Chico, MUT, 1.0, Al::Izq);
            }
        } else if let Some(h) = &self.hecho {
            match h.clone() {
                Err(e) => {
                    self.panel(l, q);
                    l.parrafo(&e, R(x, y + 14.0, an, q.3 - 20.0), L::Normal, MAL, 1.0, Al::Izq);
                }
                Ok((p, s)) => {
                    self.panel(l, q);
                    let entra = s as f64 <= lim;
                    l.texto(&p.file_name().unwrap_or_default().to_string_lossy(), R(x, y + 8.0, an, 20.0), L::Fuerte, TXT, 1.0, Al::Izq);
                    l.texto(&mb(s as f64), R(x, y + 28.0, an, 28.0), L::Cifra, TXT, 1.0, Al::Izq);
                    let d = if self.mb == 10.0 { "Discord".into() } else { format!("{} MB", numero(self.mb)) };
                    // A quien solo convierte no le importa el límite.
                    let (s1, c) = if entra { (format!("Entra en {d}"), OK) } else if self.a_mp4 { ("Convertido a MP4".into(), OK) } else { (format!("Pasa de {d}"), MAL) };
                    l.texto(&s1, R(x, y + 28.0, an, 28.0), L::ChicoFuerte, c, 1.0, Al::Der);
                    let s = if self.copiado.is_some() { "Copiado: pega con Ctrl+V" } else { "Copiar para Discord" };
                    self.boton(l, R(x, y + 62.0, an, 38.0), ic::COPIAR, s, Act::Copiar, true, true);
                    let b = (an - 8.0) / 2.0;
                    self.boton(l, R(x, y + 106.0, b, 34.0), ic::CARPETA, "Mostrar", Act::Mostrar, true, false);
                    self.boton(l, R(x + b + 8.0, y + 106.0, b, 34.0), ic::PLAY, "Abrir", Act::VerVideo, true, false);
                }
            }
        }
    }

    fn pinta_lote(&mut self, l: &Lienzo, w: f32, h: f32) {
        let r = R(20.0, 64.0, w - 40.0, h - 64.0 - 52.0);
        self.panel(l, r);
        let (x, an) = (r.0 + 20.0, r.2 - 40.0);
        let n = self.filas.len();
        let bien: Vec<_> = self.filas.iter().filter_map(|f| if let Estado::Hecho(s) = f.estado { Some((f.antes, s)) } else { None }).collect();
        let hechas = self.filas.iter().filter(|f| matches!(f.estado, Estado::Hecho(_) | Estado::Fallo)).count();
        let hecho = if self.a_mp4 { "convertidos a MP4" } else { "comprimidos" };
        let (t, s) = if self.ocupado() {
            (if self.a_mp4 { format!("Convirtiendo {n} videos a MP4") } else { format!("Comprimiendo {n} clips a menos de {} MB", numero(self.mb)) }, format!("Clip {} de {n}", (hechas + 1).min(n)))
        } else {
            let (a, d): (u64, u64) = bien.iter().fold((0, 0), |z, f| (z.0 + f.0, z.1 + f.1));
            let t = if bien.len() == n { format!("Listo: {n} clips {hecho}") } else { format!("Terminado: {} de {n} clips {hecho}", bien.len()) };
            (t, if bien.is_empty() || self.a_mp4 { String::new() } else { format!("Pasaron de {} a {} en total", mb(a as f64), mb(d as f64)) })
        };
        l.texto(&t, R(x, r.1 + 14.0, an, 28.0), L::Grande, TXT, 1.0, Al::Izq);
        l.texto(&s, R(x, r.1 + 14.0, an, 28.0), L::Normal, MUT, 1.0, Al::Der);
        let lista = R(x, r.1 + 54.0, an, r.3 - 54.0 - 64.0);
        self.baja = self.baja.clamp(0.0, (n as f32 * 60.0 - lista.3).max(0.0));
        unsafe { l.rt.PushAxisAlignedClip(&lista.d2(), D2D1_ANTIALIAS_MODE_ALIASED) };
        for (i, f) in self.filas.iter().enumerate() {
            let q = R(lista.0, lista.1 + i as f32 * 60.0 - self.baja, lista.2, 52.0);
            if q.1 > lista.1 + lista.3 || q.1 + q.3 < lista.1 {
                continue;
            }
            l.caja(q, 10.0, 0xffffff, 0.045);
            l.borde(q, 10.0, 0xbecdeb, 0.12, 1.0);
            let (c, k) = match f.estado {
                Estado::Espera => (MUT, 0.0),
                Estado::Va(k) => (LUNA, k),
                Estado::Hecho(_) => (OK, 1.0),
                Estado::Fallo => (MAL, 0.0),
            };
            let mitad = (q.2 - 40.0) / 2.0;
            l.texto(&f.nombre, R(q.0 + 14.0, q.1 + 6.0, mitad, 26.0), L::Fuerte, TXT, 1.0, Al::Izq);
            l.texto(&f.texto, R(q.0 + 26.0 + mitad, q.1 + 6.0, mitad, 26.0), L::Chico, c, 1.0, Al::Der);
            l.caja(R(q.0 + 14.0, q.1 + 38.0, q.2 - 28.0, 4.0), 2.0, 0xffffff, 0.08);
            if k > 0.0 {
                l.caja(R(q.0 + 14.0, q.1 + 38.0, (q.2 - 28.0) * k, 4.0), 2.0, c, 1.0);
            }
        }
        unsafe { l.rt.PopAxisAlignedClip() };
        let y = r.1 + r.3 - 54.0;
        self.boton(l, R(x, y, 220.0, 40.0), ic::CARPETA, "Abrir carpeta de clips", Act::Carpeta, true, true);
        if self.ocupado() {
            self.boton(l, R(x + 230.0, y, 140.0, 40.0), ic::CERRAR, "Cancelar", Act::Cancelar, true, false);
        }
    }

    // ---------- usar ----------

    fn bajo(&self, x: f32, y: f32) -> Option<Act> {
        self.zonas.iter().rev().find(|z| z.0.tiene(x, y)).and_then(|z| z.2.then_some(z.1))
    }

    fn aprieta(&mut self, x: f32, y: f32) {
        let a = self.bajo(x, y);
        if let Some(Act::Campo(c)) = a {
            if self.campo != Some(c) {
                self.aceptar();
                self.texto = match c {
                    Campo::Ini => reloj(self.a),
                    Campo::Fin => reloj(self.b),
                    Campo::Ir => reloj(self.pos()),
                    Campo::Mb => numero(self.mb),
                };
                self.campo = Some(c);
                self.cursor = self.texto.len();
                self.todo = true;
            } else {
                self.todo = false;
            }
            return self.repinta();
        }
        self.aceptar();
        self.pulsado = a;
        match a {
            Some(Act::Linea) => {
                // Cerca de una marca se arrastra la marca; en otro sitio, se va a ese momento.
                let (da, db) = ((x - self.x_de(self.a)).abs(), (x - self.x_de(self.b)).abs());
                self.viendo = false;
                self.tirar = Some(if da.min(db) > 10.0 {
                    Tirar::Cabeza
                } else if da < db || (da == db && x < self.x_de(self.a)) {
                    Tirar::Ini
                } else {
                    Tirar::Fin
                });
                self.arrastra(x);
            }
            Some(Act::Volumen) => {
                self.tirar = Some(Tirar::Volumen);
                self.arrastra(x);
            }
            _ => {}
        }
        unsafe { SetCapture(self.hwnd) };
        self.repinta();
    }

    fn arrastra(&mut self, x: f32) {
        let t = self.t_de(x);
        match self.tirar {
            Some(Tirar::Ini) => {
                self.a = t.min(self.b - 0.1).max(0.0);
                self.ir(self.a);
            }
            Some(Tirar::Fin) => {
                self.b = t.max(self.a + 0.1).min(self.dur);
                self.ir(self.b);
            }
            Some(Tirar::Cabeza) => self.ir(t),
            Some(Tirar::Volumen) => {
                self.vol = (((x - self.r_vol.0) / self.r_vol.2) as f64).clamp(0.0, 1.0);
                self.mudo = false;
                if let Some(p) = &self.player {
                    p.volumen(self.vol, false);
                }
            }
            None => {}
        }
        self.repinta();
    }

    fn suelta(&mut self, x: f32, y: f32) {
        let p = self.pulsado.take();
        if self.tirar.take().is_none() && p.is_some() && self.bajo(x, y) == p {
            self.hacer(p.unwrap());
        }
        self.repinta();
    }

    fn hacer(&mut self, a: Act) {
        match a {
            Act::Abrir | Act::AbrirComprimir | Act::AbrirVarios | Act::AbrirMkv => unsafe {
                // El diálogo se abre fuera de aquí: mientras está abierto, la ventana sigue viva.
                let n = if a == Act::Abrir { 0 } else if a == Act::AbrirComprimir { 1 } else if a == Act::AbrirVarios { 2 } else { 3 };
                let _ = PostMessageW(self.hwnd, WM_ELEGIR, WPARAM(n), LPARAM(0));
            },
            Act::Paso => {
                let p = [1, 5, 30, 60, 300];
                self.salto = p[(p.iter().position(|n| *n == self.salto).unwrap_or(0) + 1) % p.len()];
            }
            Act::Salto(n) => self.ir(self.pos() + n as f64),
            Act::Play => self.alternar(),
            Act::MarcaIni if self.dur > 0.0 => {
                let p = self.pos();
                // Marcar el inicio más allá del final empieza un recorte nuevo.
                if p >= self.b - 0.1 {
                    self.b = self.dur;
                }
                self.a = p.min(self.b - 0.1).max(0.0);
            }
            Act::MarcaFin if self.dur > 0.0 => {
                let p = self.pos();
                if p <= self.a + 0.1 {
                    self.a = 0.0;
                }
                self.b = p.max(self.a + 0.1).min(self.dur);
            }
            Act::VerRecorte => self.ver_recorte(),
            Act::Zoom(0) => (self.v0, self.v1) = (0.0, self.dur),
            Act::Zoom(2) => {
                // El recorte entero, con algo de margen a los lados.
                let n = ((self.b - self.a) * 1.3).clamp(2.0f64.min(self.dur), self.dur);
                self.v0 = ((self.a + self.b - n) / 2.0).clamp(0.0, self.dur - n);
                self.v1 = self.v0 + n;
            }
            Act::Mudo => {
                self.mudo = !self.mudo;
                if let Some(p) = &self.player {
                    p.volumen(self.vol, self.mudo);
                }
            }
            Act::Velocidad => {
                self.vel = match self.vel {
                    v if v < 1.0 => 1.0,
                    v if v < 1.5 => 1.5,
                    v if v < 2.0 => 2.0,
                    _ => 0.5,
                };
                if let Some(p) = &self.player {
                    p.velocidad(self.vel);
                }
            }
            Act::Completa => self.pantalla_completa(),
            Act::Exportar(Modo::Peso) if self.opciones_fps().is_some() => {
                self.hecho = None;
                self.pregunta = true;
            }
            // Si no hubo que elegir, se quedan los fps que tenga.
            Act::Exportar(m) => self.exportar(m, if m == Modo::Peso { self.clip.as_ref().map(|c| c.fps) } else { None }),
            Act::Fps(n) => self.exportar(Modo::Peso, Some(n as f64)),
            Act::NoFps => self.pregunta = false,
            Act::Cancelar => {
                if let Some(t) = &self.trabajo {
                    t.ctl.cancelar();
                }
            }
            Act::Copiar | Act::Mostrar | Act::VerVideo => {
                if let Some(Ok((p, _))) = &self.hecho {
                    match a {
                        Act::Copiar => {
                            if copiar_archivo(self.hwnd, p) {
                                self.copiado = Some(Instant::now());
                            }
                        }
                        Act::Mostrar => mostrar(p),
                        _ => ejecutar(p),
                    }
                }
            }
            Act::Carpeta => {
                if let Some(d) = &self.carpeta {
                    ejecutar(d);
                }
            }
            _ => {}
        }
        self.ritmo();
        self.repinta();
    }

    fn zoom(&mut self, k: f64, centro: f64) {
        let v = self.v1 - self.v0;
        let n = (v * k).clamp(2.0f64.min(self.dur), self.dur);
        let c = centro.clamp(self.v0, self.v1);
        self.v0 = (c - (c - self.v0) * n / v.max(0.001)).clamp(0.0, self.dur - n);
        self.v1 = self.v0 + n;
        self.repinta();
    }

    fn rueda(&mut self, d: f32, x: f32, y: f32, mays: bool) {
        if self.vista == Vista::Lote {
            self.baja -= d * 60.0;
        } else if self.vista == Vista::Editor && self.dur > 0.0 && y > self.r_linea.1 - 6.0 && y < self.r_linea.1 + self.r_linea.3 && x < self.r_linea.0 + self.r_linea.2 + 10.0 {
            if mays {
                let v = self.v1 - self.v0;
                self.v0 = (self.v0 - d as f64 * v * 0.15).clamp(0.0, self.dur - v);
                self.v1 = self.v0 + v;
            } else {
                self.zoom(0.8f64.powf(d as f64), self.t_de(x));
            }
        }
        self.repinta();
    }

    /// Da por bueno lo escrito en la casilla.
    fn aceptar(&mut self) {
        let Some(c) = self.campo.take() else { return };
        let s = std::mem::take(&mut self.texto);
        if c == Campo::Mb {
            if let Ok(n) = s.trim().replace(',', ".").parse::<f64>() {
                if n.is_finite() {
                    self.mb = (n.clamp(1.0, 100_000.0) * 100.0).round() / 100.0;
                }
            }
            return self.repinta();
        }
        let Some(t) = motor::tiempo(&s).filter(|_| self.dur > 0.0) else { return self.repinta() };
        let t = t.min(self.dur);
        match c {
            // Sin cambios no se toca: lo escrito va redondeado a décimas.
            Campo::Ini if s != reloj(self.a) => {
                self.a = t;
                if self.b < self.a {
                    std::mem::swap(&mut self.a, &mut self.b);
                }
                self.ir(self.a);
            }
            Campo::Fin if s != reloj(self.b) => {
                self.b = t;
                if self.b < self.a {
                    std::mem::swap(&mut self.a, &mut self.b);
                }
                self.ir(self.b);
            }
            Campo::Ir => self.ir(t),
            _ => {}
        }
        self.repinta();
    }

    fn letra(&mut self, c: char) {
        if self.campo.is_none() || !(c.is_ascii_digit() || ":.,".contains(c)) {
            return;
        }
        if std::mem::take(&mut self.todo) {
            self.texto.clear();
            self.cursor = 0;
        }
        if self.texto.len() < 12 {
            self.texto.insert(self.cursor, c);
            self.cursor += 1;
        }
        self.repinta();
    }

    fn tecla(&mut self, k: VIRTUAL_KEY, ctrl: bool, mays: bool) {
        if self.campo.is_some() {
            let todo = self.todo;
            match k {
                VK_RETURN | VK_TAB => self.aceptar(),
                VK_ESCAPE => self.campo = None,
                VK_BACK | VK_DELETE if todo => {
                    self.texto.clear();
                    (self.cursor, self.todo) = (0, false);
                }
                VK_BACK if self.cursor > 0 => {
                    self.cursor -= 1;
                    self.texto.remove(self.cursor);
                }
                VK_DELETE if self.cursor < self.texto.len() => {
                    self.texto.remove(self.cursor);
                }
                VK_LEFT | VK_HOME => {
                    self.cursor = if todo || k == VK_HOME { 0 } else { self.cursor.saturating_sub(1) };
                    self.todo = false;
                }
                VK_RIGHT | VK_END => {
                    self.cursor = if todo || k == VK_END { self.texto.len() } else { (self.cursor + 1).min(self.texto.len()) };
                    self.todo = false;
                }
                VK_A if ctrl => self.todo = true,
                VK_V if ctrl => {
                    for c in pegar(self.hwnd).trim().chars() {
                        self.letra(c);
                    }
                }
                _ => {}
            }
            return self.repinta();
        }
        if ctrl && k == VK_O && !self.ocupado() {
            return self.hacer(Act::Abrir);
        }
        if self.vista != Vista::Editor || self.dur <= 0.0 {
            return;
        }
        let paso = if mays { 5.0 } else if ctrl { 30.0 } else { 1.0 / 30.0 };
        match k {
            VK_I => self.hacer(Act::MarcaIni),
            VK_O => self.hacer(Act::MarcaFin),
            VK_K => self.alternar(),
            VK_F => self.pantalla_completa(),
            VK_M => self.hacer(Act::Mudo),
            VK_ESCAPE if self.completa.is_some() => self.pantalla_completa(),
            VK_ESCAPE if self.pregunta => self.hacer(Act::NoFps),
            VK_SPACE => {
                if self.player.as_ref().is_some_and(|p| p.pausado()) {
                    self.ver_recorte()
                } else {
                    self.alternar()
                }
            }
            VK_LEFT => self.ir(self.pos() - paso),
            VK_RIGHT => self.ir(self.pos() + paso),
            VK_PRIOR => self.ir(self.pos() - if ctrl { 300.0 } else { 60.0 }),
            VK_NEXT => self.ir(self.pos() + if ctrl { 300.0 } else { 60.0 }),
            VK_HOME => self.ir(0.0),
            VK_END => self.ir(self.dur),
            _ => {}
        }
    }

    fn soltados(&mut self, v: Vec<PathBuf>) {
        let mut v: Vec<_> = v.into_iter().filter(|p| p.is_file() && es_video(p)).collect();
        if v.len() > 1 {
            self.lote(v, Modo::Completo);
        } else if let Some(p) = v.pop() {
            self.abrir(p, false);
        }
    }

    fn guardar(&self) {
        if let Some(p) = ajustes() {
            let _ = std::fs::write(p, format!("mb={}\nsalto={}\nvolumen={}\nmudo={}\n", self.mb, self.salto, self.vol, self.mudo));
        }
    }

    fn cargar(&mut self) {
        let t = ajustes().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        for (k, v) in t.lines().filter_map(|l| l.split_once('=')) {
            match k {
                "mb" => self.mb = v.parse().ok().filter(|n: &f64| (1.0..=100_000.0).contains(n)).unwrap_or(10.0),
                "salto" => self.salto = v.parse().ok().filter(|n| [1, 5, 30, 60, 300].contains(n)).unwrap_or(5),
                "volumen" => self.vol = v.parse::<f64>().unwrap_or(1.0).clamp(0.0, 1.0),
                "mudo" => self.mudo = v == "true",
                _ => {}
            }
        }
    }
}

const LADO: f32 = 330.0;

fn falta(s: f32) -> String {
    let s = s.round() as u32;
    if s < 60 { format!("{s} s") } else if s < 3600 { format!("{} min {} s", s / 60, s % 60) } else { format!("{} h {} min", s / 3600, s / 60 % 60) }
}

fn despierta(h: isize) {
    unsafe { let _ = PostMessageW(HWND(h as _), WM_MSG, WPARAM(0), LPARAM(0)); }
}

// ---------- Windows ----------

fn ejecutar(p: &Path) {
    unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(p.as_os_str()), None, None, SW_SHOWNORMAL) };
}

/// Abre la carpeta con el archivo señalado, en RustyFiles si es quien abre las carpetas en este PC.
fn mostrar(p: &Path) {
    unsafe {
        let (mut b, mut n) = ([0u16; 1024], 1024);
        if AssocQueryStringW(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, w!("Folder"), w!("open"), PWSTR(b.as_mut_ptr()), &mut n).is_ok() {
            let exe = PathBuf::from(PWSTR(b.as_mut_ptr()).to_string().unwrap_or_default());
            if exe.file_stem().is_some_and(|s| s.eq_ignore_ascii_case("rustyfiles")) {
                let orden = HSTRING::from(format!("/select,\"{}\"", p.display()));
                if ShellExecuteW(None, w!("open"), &HSTRING::from(exe.as_os_str()), &orden, None, SW_SHOWNORMAL).0 as isize > 32 {
                    return;
                }
            }
        }
        let id = ILCreateFromPathW(&HSTRING::from(p.as_os_str()));
        if !id.is_null() {
            let _ = SHOpenFolderAndSelectItems(id, None, 0);
            ILFree(Some(id));
        }
    }
}

/// Deja el archivo en el portapapeles, como si se copiara en el Explorador.
fn copiar_archivo(h: HWND, p: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    let ruta: Vec<u16> = p.as_os_str().encode_wide().chain([0, 0]).collect();
    let cab = std::mem::size_of::<DROPFILES>();
    unsafe {
        let Ok(m) = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, cab + ruta.len() * 2) else { return false };
        let q = GlobalLock(m) as *mut u8;
        (q as *mut DROPFILES).write_unaligned(DROPFILES { pFiles: cab as u32, fWide: TRUE, ..Default::default() });
        std::ptr::copy_nonoverlapping(ruta.as_ptr() as *const u8, q.add(cab), ruta.len() * 2);
        let _ = GlobalUnlock(m);
        let mut bien = false;
        if OpenClipboard(h).is_ok() {
            bien = EmptyClipboard().is_ok() && SetClipboardData(CF_HDROP.0 as u32, HANDLE(m.0)).is_ok();
            let _ = CloseClipboard();
        }
        if !bien {
            let _ = GlobalFree(m);
        }
        bien
    }
}

fn pegar(h: HWND) -> String {
    unsafe {
        if OpenClipboard(h).is_err() {
            return String::new();
        }
        let s = GetClipboardData(CF_UNICODETEXT.0 as u32)
            .ok()
            .and_then(|m| {
                let q = GlobalLock(HGLOBAL(m.0)) as *const u16;
                let s = (!q.is_null()).then(|| PCWSTR(q).to_string().unwrap_or_default());
                let _ = GlobalUnlock(HGLOBAL(m.0));
                s
            })
            .unwrap_or_default();
        let _ = CloseClipboard();
        s
    }
}

/// El selector de Windows. Quien tenga RustyFiles verá el suyo: se pone en lugar de este, no del clásico.
unsafe fn elegir(h: HWND, varios: bool, mkv: bool) -> Result<Vec<PathBuf>> {
    let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
    let f = [
        COMDLG_FILTERSPEC { pszName: w!("Videos MKV"), pszSpec: w!("*.mkv") },
        COMDLG_FILTERSPEC { pszName: w!("Videos"), pszSpec: w!("*.mkv;*.mp4;*.mov;*.webm;*.avi;*.m4v;*.ts;*.flv;*.wmv;*.mpg;*.mpeg;*.m2ts;*.3gp") },
        COMDLG_FILTERSPEC { pszName: w!("Todos los archivos"), pszSpec: w!("*.*") },
    ];
    d.SetFileTypes(if mkv { &f } else { &f[1..] })?;
    if varios {
        d.SetOptions(d.GetOptions()? | FOS_ALLOWMULTISELECT)?;
    }
    if let Err(e) = d.Show(h) {
        // Cancelar no es un error.
        return if e.code() == windows::core::HRESULT::from_win32(1223) { Ok(Vec::new()) } else { Err(e) };
    }
    let r = d.GetResults()?;
    let mut v = Vec::new();
    for i in 0..r.GetCount()? {
        let s = r.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
        v.push(PathBuf::from(s.to_string().unwrap_or_default()));
        CoTaskMemFree(Some(s.0 as _));
    }
    Ok(v)
}
unsafe fn sueltos(d: HDROP) -> Vec<PathBuf> {
    let n = DragQueryFileW(d, u32::MAX, None);
    let v = (0..n)
        .map(|i| {
            let mut b = vec![0u16; DragQueryFileW(d, i, None) as usize + 1];
            let k = DragQueryFileW(d, i, Some(&mut b)) as usize;
            PathBuf::from(HSTRING::from_wide(&b[..k]).unwrap_or_default().to_os_string())
        })
        .collect();
    DragFinish(d);
    v
}

/// Si el programa se cierra de golpe, Windows cierra también los FFmpeg que haya abierto.
unsafe fn atar_hijos() {
    let Ok(j) = CreateJobObjectW(None, None) else { return };
    let mut i = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    // Lo que se abre para el usuario (carpeta, video) sí puede seguir vivo.
    i.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_BREAKAWAY_OK;
    let _ = SetInformationJobObject(j, JobObjectExtendedLimitInformation, &i as *const _ as _, std::mem::size_of_val(&i) as u32);
    HIJOS = j.0 as isize;
}

pub fn atar(h: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    unsafe {
        if HIJOS != 0 {
            let _ = AssignProcessToJobObject(HANDLE(HIJOS as _), HANDLE(h.as_raw_handle()));
        }
    }
}

static mut HIJOS: isize = 0;

fn apretada(k: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(k.0 as i32) < 0 }
}

unsafe extern "system" fn hijo(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let _ = PostMessageW(GetParent(h).unwrap_or_default(), WM_TOQUE, WPARAM((m == WM_LBUTTONDBLCLK) as usize), LPARAM(0));
            LRESULT(0)
        }
        WM_DROPFILES | WM_MOUSEWHEEL => SendMessageW(GetParent(h).unwrap_or_default(), m, wp, lp),
        WM_ERASEBKGND => LRESULT(1),
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

unsafe extern "system" fn ventana(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let Some(a) = app() else { return DefWindowProcW(h, m, wp, lp) };
    let punto = || {
        let k = 96.0 / a.dpi;
        ((lp.0 as i16) as f32 * k, ((lp.0 >> 16) as i16) as f32 * k)
    };
    match m {
        WM_PAINT => {
            let mut p = PAINTSTRUCT::default();
            BeginPaint(h, &mut p);
            a.pintar();
            let _ = EndPaint(h, &p);
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_TIMER => a.tic(),
        WM_SIZE => {
            if wp.0 as u32 != SIZE_MINIMIZED {
                if let Some(l) = &a.lz {
                    let _ = l.rt.Resize(&D2D_SIZE_U { width: (lp.0 as u32 & 0xffff).max(1), height: (lp.0 as u32 >> 16).max(1) });
                }
                a.colocar();
            }
            a.ritmo();
            a.repinta();
        }
        WM_DPICHANGED => {
            a.dpi = (wp.0 & 0xffff) as f32;
            a.lz = None;
            let r = *(lp.0 as *const RECT);
            let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            a.colocar();
            a.repinta();
        }
        WM_GETMINMAXINFO => {
            let i = &mut *(lp.0 as *mut MINMAXINFO);
            let k = a.dpi / 96.0;
            i.ptMinTrackSize = POINT { x: (1080.0 * k) as i32, y: (790.0 * k) as i32 };
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let (x, y) = punto();
            a.aprieta(x, y);
        }
        WM_MOUSEMOVE => {
            let (x, y) = punto();
            a.raton = (x, y);
            if a.tirar.is_some() {
                a.arrastra(x);
            }
            let e = a.bajo(x, y);
            if e != a.encima {
                a.encima = e;
                a.repinta();
            }
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = TrackMouseEvent(&mut t);
        }
        WM_MOUSELEAVE => {
            a.encima = None;
            a.repinta();
        }
        WM_LBUTTONUP => {
            let (x, y) = punto();
            let _ = ReleaseCapture();
            a.suelta(x, y);
        }
        WM_CAPTURECHANGED => a.tirar = if a.pulsado.is_some() { a.tirar } else { None },
        WM_MOUSEWHEEL => {
            let mut p = POINT { x: (lp.0 as i16) as i32, y: ((lp.0 >> 16) as i16) as i32 };
            let _ = ScreenToClient(h, &mut p);
            let k = 96.0 / a.dpi;
            a.rueda((wp.0 >> 16) as i16 as f32 / 120.0, p.x as f32 * k, p.y as f32 * k, wp.0 & 4 != 0);
        }
        WM_SETCURSOR if lp.0 as u32 & 0xffff == HTCLIENT => {
            let c = match a.encima {
                Some(Act::Campo(_)) => IDC_IBEAM,
                Some(Act::Linea) => {
                    let x = a.raton.0;
                    if (x - a.x_de(a.a)).abs() <= 10.0 || (x - a.x_de(a.b)).abs() <= 10.0 { IDC_SIZEWE } else { IDC_HAND }
                }
                Some(_) => IDC_HAND,
                None => IDC_ARROW,
            };
            SetCursor(LoadCursorW(None, c).unwrap_or_default());
            return LRESULT(1);
        }
        WM_KEYDOWN => a.tecla(VIRTUAL_KEY(wp.0 as u16), apretada(VK_CONTROL), apretada(VK_SHIFT)),
        WM_CHAR => a.letra(char::from_u32(wp.0 as u32).unwrap_or('\0')),
        WM_DROPFILES => {
            let v = sueltos(HDROP(wp.0 as _));
            let _ = SetForegroundWindow(h);
            a.soltados(v);
        }
        WM_ELEGIR => {
            // Un selector a la vez.
            static ABIERTO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
            if ABIERTO.swap(true, std::sync::atomic::Ordering::Relaxed) {
                return LRESULT(0);
            }
            let r = elegir(h, wp.0 >= 2, wp.0 == 3);
            ABIERTO.store(false, std::sync::atomic::Ordering::Relaxed);
            if let Some(a) = app() {
                if let Err(e) = &r {
                    a.error = Some(format!("Windows no pudo abrir el selector de archivos ({:08X}). Arrastra el video aquí.", e.code().0));
                    a.repinta();
                }
                let v = r.unwrap_or_default();
                match (wp.0, v.len()) {
                    (_, 0) => {}
                    (2, _) => a.lote(v, Modo::Completo),
                    (3, _) => a.lote(v, Modo::Mp4),
                    (n, _) => a.abrir(v[0].clone(), n == 1),
                }
            }
        }
        WM_TOQUE => {
            a.aceptar();
            // El doble clic llega como clic + doble clic: el segundo deshace la pausa del primero.
            a.alternar();
            if wp.0 == 1 {
                a.pantalla_completa();
            }
        }
        WM_VIDEO => a.evento_video(wp.0 as i32),
        WM_MSG => a.mensajes(),
        WM_CLOSE => {
            if a.ocupado() && MessageBoxW(h, w!("Todavía se está procesando un video. ¿Cerrar y cancelarlo?"), w!("Recortador de Clips"), MB_YESNO | MB_ICONQUESTION) != IDYES {
                return LRESULT(0);
            }
            let _ = DestroyWindow(h);
        }
        WM_DESTROY => {
            a.guardar();
            if let Some(p) = a.player.take() {
                p.cerrar();
            }
            if let Some(t) = a.trabajo.take() {
                t.ctl.cancelar();
                // Un momento para que se borre el archivo a medias.
                let fin = Instant::now();
                while fin.elapsed().as_millis() < 1500 {
                    match a.rx.try_recv() {
                        Ok(Msg::Fin(..)) if !a.en_lote => break,
                        Ok(Msg::FinLote) => break,
                        _ => std::thread::sleep(std::time::Duration::from_millis(10)),
                    }
                }
            }
            PostQuitMessage(0);
        }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    LRESULT(0)
}

fn main() -> Result<()> {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if std::env::args_os().nth(1).is_some_and(|a| a == "--desinstalar") {
            actualizar::desinstalar();
            return Ok(());
        }
        atar_hijos();
        std::thread::spawn(motor::limpia);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()?;
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let icono = LoadIconW(inst, PCWSTR(1 as _)).unwrap_or_default();
        let c = WNDCLASSW { lpfnWndProc: Some(ventana), hInstance: inst, hIcon: icono, lpszClassName: w!("RecortadorDeClips"), style: CS_DBLCLKS, ..Default::default() };
        RegisterClassW(&c);
        let c = WNDCLASSW { lpfnWndProc: Some(hijo), hInstance: inst, lpszClassName: w!("RecortadorVideo"), style: CS_DBLCLKS, hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0), hCursor: LoadCursorW(None, IDC_HAND)?, ..Default::default() };
        RegisterClassW(&c);

        // Ventana centrada, sin pasarse de la pantalla.
        let k = GetDpiForSystem() as f32 / 96.0;
        let mut t = RECT::default();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut t as *mut _ as _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))?;
        let (an, al) = (((1280.0 * k) as i32).min(t.right - t.left), ((900.0 * k) as i32).min(t.bottom - t.top));
        let hwnd = CreateWindowExW(
            WS_EX_ACCEPTFILES, w!("RecortadorDeClips"), w!("Recortador de Clips"), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            t.left + (t.right - t.left - an) / 2, t.top + (t.bottom - t.top - al) / 2, an, al, None, None, inst, None,
        )?;
        let vhwnd = CreateWindowExW(WS_EX_ACCEPTFILES, w!("RecortadorVideo"), w!(""), WS_CHILD, 0, 0, 10, 10, hwnd, None, inst, None)?;
        // Si se abre como administrador, que igual se pueda arrastrar desde el explorador de archivos.
        for v in [hwnd, vhwnd] {
            for m in [WM_DROPFILES, WM_COPYDATA, 0x49] {
                let _ = ChangeWindowMessageFilterEx(v, m, MSGFLT_ALLOW, None);
            }
        }
        let si = TRUE;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &si as *const _ as _, 4);

        let f2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let (tx, rx) = channel();
        let mut a = App {
            hwnd, vhwnd, f2d, dw, lz: None, dpi: GetDpiForWindow(hwnd) as f32,
            zonas: vec![], encima: None, pulsado: None, raton: (0.0, 0.0), vista: Vista::Inicio, ff: motor::ffmpeg(), tx, rx,
            turno: 0, clip: None, archivo: None, carpeta: None, error: None, comprimir_al_abrir: false,
            dur: 0.0, a: 0.0, b: 0.0, v0: 0.0, v1: 0.0, r_linea: R::default(), r_vol: R::default(), r_video: R::default(), tirar: None,
            player: None, se_ve: false, viendo: false, salto: 5, vol: 1.0, mudo: false, vel: 1.0, completa: None,
            foto: None, foto_datos: None, foto_t: 0.0, foto_en_curso: false, foto_otra: false,
            campo: None, texto: String::new(), cursor: 0, todo: false,
            mb: 10.0, nueva: None, pregunta: false, trabajo: None, hecho: None, copiado: None, filas: vec![], baja: 0.0, en_lote: false, a_mp4: false,
        };
        a.cargar();
        if a.ff.is_none() {
            a.error = Some("Falta ffmpeg.exe junto al programa: sin él no se puede exportar.".into());
        }
        let (tx, h) = (a.tx.clone(), hwnd.0 as isize);
        std::thread::spawn(move || {
            if let Some(v) = actualizar::buscar() {
                let _ = tx.send(Msg::Nueva(v));
                despierta(h);
            }
        });
        APP = Some(a);
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        // «Abrir con» o soltar un video sobre el icono.
        let v: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
        if let Some(a) = app() {
            a.soltados(v);
            a.ritmo();
        }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    // Sin esperar a los hilos que queden leyendo un video.
    std::process::exit(0)
}
