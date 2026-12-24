//! Reproductor: usa el que trae Windows (Media Foundation), con la tarjeta gráfica.

use std::path::Path;
use windows::core::{implement, Interface, Result, BSTR, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Avisos del reproductor: wParam es el evento.
pub const WM_VIDEO: u32 = WM_APP + 1;

#[implement(IMFMediaEngineNotify)]
struct Avisos(isize);

impl IMFMediaEngineNotify_Impl for Avisos_Impl {
    fn EventNotify(&self, event: u32, _p1: usize, dato: u32) -> Result<()> {
        unsafe { PostMessageW(HWND(self.0 as _), WM_VIDEO, WPARAM(event as usize), LPARAM(dato as isize)) }
    }
}

pub struct Player {
    eng: IMFMediaEngineEx,
    hwnd: HWND,
    /// Último salto pedido mientras el anterior no acaba.
    pendiente: Option<f64>,
    /// Hacia dónde va el salto en curso.
    destino: Option<f64>,
}

impl Player {
    pub unsafe fn new(video: HWND, ventana: HWND) -> Result<Player> {
        MFStartup(MF_VERSION, MFSTARTUP_FULL)?;
        let mut attr = None;
        MFCreateAttributes(&mut attr, 4)?;
        let attr = attr.unwrap();
        let avisos: IMFMediaEngineNotify = Avisos(ventana.0 as isize).into();
        attr.SetUnknown(&MF_MEDIA_ENGINE_CALLBACK, &avisos)?;
        attr.SetUINT64(&MF_MEDIA_ENGINE_PLAYBACK_HWND, video.0 as u64)?;
        attr.SetUINT32(&MF_MEDIA_ENGINE_VIDEO_OUTPUT_FORMAT, 87)?; // B8G8R8A8
        // Con el dispositivo de la gráfica, decodifica ella; si falla, lo hace el procesador.
        if let Ok(m) = grafica() {
            attr.SetUnknown(&MF_MEDIA_ENGINE_DXGI_MANAGER, &m)?;
        }
        let f: IMFMediaEngineClassFactory = CoCreateInstance(&CLSID_MFMediaEngineClassFactory, None, CLSCTX_INPROC_SERVER)?;
        let eng: IMFMediaEngineEx = f.CreateInstance(0, &attr)?.cast()?;
        let _ = eng.SetPreload(MF_MEDIA_ENGINE_PRELOAD_AUTOMATIC);
        Ok(Player { eng, hwnd: video, pendiente: None, destino: None })
    }

    pub fn abrir(&mut self, p: &Path) -> Result<()> {
        self.pendiente = None;
        self.destino = None;
        unsafe {
            let s = MFCreateFile(MF_ACCESSMODE_READ, MF_OPENMODE_FAIL_IF_NOT_EXIST, MF_FILEFLAGS_NONE, &HSTRING::from(p.as_os_str()))?;
            // Solo importa la extensión: el nombre real podría llevar signos raros para una dirección.
            let ext = p.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or("mp4".into());
            // Esto ya lo carga; con Load() además, buscaría en el disco ese nombre de relleno.
            self.eng.SetSourceFromByteStream(&s, &BSTR::from(format!("video.{ext}")))
        }
    }

    pub fn play(&self) {
        unsafe { let _ = self.eng.Play(); }
    }
    pub fn pause(&self) {
        unsafe { let _ = self.eng.Pause(); }
    }
    pub fn pausado(&self) -> bool {
        unsafe { self.eng.IsPaused().as_bool() || self.eng.IsEnded().as_bool() }
    }
    pub fn duracion(&self) -> f64 {
        let d = unsafe { self.eng.GetDuration() };
        if d.is_finite() { d } else { 0.0 }
    }
    pub fn pos(&self) -> f64 {
        self.pendiente.or(self.destino).unwrap_or_else(|| unsafe { self.eng.GetCurrentTime() })
    }

    /// Salta a `t`. Si aún va camino de otro punto, se queda con el último pedido.
    pub fn ir(&mut self, t: f64) {
        unsafe {
            if self.destino.is_some() {
                self.pendiente = Some(t);
            } else if self.eng.SetCurrentTime(t).is_ok() {
                self.destino = Some(t);
            }
        }
    }

    /// El salto terminó: sigue con el pendiente, si lo hay.
    pub fn llegado(&mut self) {
        self.destino = None;
        if let Some(t) = self.pendiente.take() {
            self.ir(t);
        }
    }

    pub fn volumen(&self, v: f64, mudo: bool) {
        unsafe {
            let _ = self.eng.SetVolume(v);
            let _ = self.eng.SetMuted(mudo);
        }
    }
    pub fn velocidad(&self, v: f64) {
        unsafe {
            let _ = self.eng.SetDefaultPlaybackRate(v);
            let _ = self.eng.SetPlaybackRate(v);
        }
    }
    pub fn ajustar(&self) {
        unsafe {
            let mut r = RECT::default();
            let _ = GetClientRect(self.hwnd, &mut r);
            let _ = self.eng.UpdateVideoStream(None, Some(&r), Some(&MFARGB { rgbBlue: 0, rgbGreen: 0, rgbRed: 0, rgbAlpha: 255 }));
        }
    }
    pub fn cerrar(&self) {
        unsafe { let _ = self.eng.Shutdown(); }
    }
}

unsafe fn grafica() -> Result<IMFDXGIDeviceManager> {
    let mut d = None;
    D3D11CreateDevice(
        None, D3D_DRIVER_TYPE_HARDWARE, None, D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
        None, D3D11_SDK_VERSION, Some(&mut d), None, None,
    )?;
    let d = d.unwrap();
    let _ = d.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
    let (mut ficha, mut m) = (0, None);
    MFCreateDXGIDeviceManager(&mut ficha, &mut m)?;
    let m = m.unwrap();
    m.ResetDevice(&d, ficha)?;
    Ok(m)
}
