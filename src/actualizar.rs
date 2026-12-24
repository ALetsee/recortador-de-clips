//! Actualizaciones desde las Releases de GitHub, y desinstalar.
//! Solo se pregunta qué versión hay; no se manda nada del usuario ni de sus videos.

use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Networking::WinHttp::*;
use windows::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Registry::{RegDeleteTreeW, HKEY_CURRENT_USER};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const EXE: &str = "Recortador de Clips.exe";
const SIN_VENTANA: u32 = 0x0800_0000;
/// Con RECORTADOR_ORIGEN al compilar se prueba contra un servidor propio.
const ORIGEN: &str = match option_env!("RECORTADOR_ORIGEN") {
    Some(s) => s,
    None => "https://github.com/ALetsee/recortador-de-clips/releases/latest/download",
};

/// Cierra solo los identificadores de WinHTTP.
struct H(*mut core::ffi::c_void);
impl Drop for H {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { let _ = WinHttpCloseHandle(self.0); }
        }
    }
}

fn bajar(url: &str, maximo: usize) -> Option<Vec<u8>> {
    let segura = url.starts_with("https://");
    let (servidor, ruta) = url.split_once("://")?.1.split_once('/')?;
    let (servidor, puerto) = match servidor.split_once(':') {
        Some((s, p)) => (s, p.parse().ok()?),
        None => (servidor, if segura { 443 } else { 80 }),
    };
    unsafe {
        let s = H(WinHttpOpen(w!("RecortadorDeClips"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0));
        if s.0.is_null() {
            return None;
        }
        let c = H(WinHttpConnect(s.0, &HSTRING::from(servidor), puerto, 0));
        if c.0.is_null() {
            return None;
        }
        let banderas = if segura { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
        let r = H(WinHttpOpenRequest(c.0, w!("GET"), &HSTRING::from(format!("/{ruta}")), PCWSTR::null(), PCWSTR::null(), std::ptr::null(), banderas));
        if r.0.is_null() {
            return None;
        }
        WinHttpSendRequest(r.0, None, None, 0, 0, 0).ok()?;
        WinHttpReceiveResponse(r.0, std::ptr::null_mut()).ok()?;
        let (mut estado, mut n) = (0u32, 4u32);
        WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut estado as *mut _ as _), &mut n, std::ptr::null_mut()).ok()?;
        if estado != 200 {
            return None;
        }
        let (mut d, mut b) = (Vec::new(), vec![0u8; 65536]);
        loop {
            let mut n = 0;
            WinHttpReadData(r.0, b.as_mut_ptr() as _, b.len() as u32, &mut n).ok()?;
            if n == 0 {
                return Some(d);
            }
            d.extend_from_slice(&b[..n as usize]);
            if d.len() > maximo {
                return None;
            }
        }
    }
}

fn sha256(d: &[u8]) -> Option<String> {
    let mut h = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, d, &mut h).ok().ok()? };
    Some(h.iter().map(|b| format!("{b:02x}")).collect())
}

fn partes(v: &str) -> Option<Vec<u32>> {
    v.split('.').map(|p| p.parse().ok()).collect()
}

/// «1.2.0 <sha256>» → la versión y su huella, si es más nueva que `actual`.
fn mas_nueva<'a>(t: &'a str, actual: &str) -> Option<(&'a str, &'a str)> {
    let (v, h) = t.trim().split_once(' ')?;
    let h = h.trim();
    (h.len() == 64 && partes(v)? > partes(actual)?).then_some((v, h))
}

/// Borra lo que dejó una actualización anterior, que no se podía borrar con el programa abierto.
fn limpia(dir: &Path) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n.ends_with(".viejo") && (n.starts_with(EXE) || n.starts_with("ffmpeg.exe")) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// Busca una versión nueva y la deja puesta. Devuelve cuál, para avisar; si algo falla, no molesta.
pub fn buscar() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    // Las copias de prueba no se tocan.
    if exe.file_name()? != EXE {
        return None;
    }
    let dir = exe.parent()?;
    limpia(dir);
    let t = String::from_utf8(bajar(&format!("{ORIGEN}/version.txt"), 4096)?).ok()?;
    let (version, huella) = mas_nueva(&t, VERSION)?;
    // Si aquí no se puede escribir, no tiene caso bajarla.
    let prueba = dir.join(format!("actualizar-{}.tmp", std::process::id()));
    std::fs::write(&prueba, b"").ok()?;
    let _ = std::fs::remove_file(&prueba);
    let d = bajar(&format!("{ORIGEN}/Instalar-Recortador-de-Clips.exe"), 200 << 20)?;
    if sha256(&d)? != huella.to_lowercase() {
        return None;
    }
    let p = std::env::temp_dir().join(format!("recortador-{version}-{}.exe", std::process::id()));
    let _ = std::fs::remove_file(&p);
    std::fs::File::create_new(&p).ok()?.write_all(&d).ok()?;
    let r = std::process::Command::new(&p).arg("--actualizar").arg(dir).status();
    let _ = std::fs::remove_file(&p);
    r.ok()?.success().then(|| version.to_string())
}

fn carpeta(id: &windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KNOWN_FOLDER_FLAG(0), None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}

/// Lo llama «Aplicaciones» de Windows. Borra solo los archivos del programa.
pub fn desinstalar() {
    let titulo = w!("Recortador de Clips");
    unsafe {
        if MessageBoxW(None, w!("¿Quitar Recortador de Clips de esta PC?\n\nTus videos y tus clips no se tocan."), titulo, MB_YESNO | MB_ICONQUESTION) != IDYES {
            return;
        }
        while FindWindowW(w!("RecortadorDeClips"), PCWSTR::null()).is_ok() {
            if MessageBoxW(None, w!("Cierra primero el Recortador de Clips y presiona Reintentar."), titulo, MB_RETRYCANCEL | MB_ICONWARNING) != IDRETRY {
                return;
            }
        }
        for id in [&FOLDERID_Desktop, &FOLDERID_Programs] {
            if let Some(d) = carpeta(id) {
                let _ = std::fs::remove_file(d.join("Recortador de Clips.lnk"));
            }
        }
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\RecortadorDeClips"));
    }
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(dir) = exe.parent() else { return };
    limpia(dir);
    for n in ["ffmpeg.exe", "ajustes.ini"] {
        let _ = std::fs::remove_file(dir.join(n));
    }
    // El .exe no puede borrarse a sí mismo: lo borra Windows en cuanto se cierre. La carpeta, solo si quedó vacía.
    let _ = std::process::Command::new("cmd")
        .raw_arg(format!("/d /c \"ping -n 3 127.0.0.1 >nul & del /q \"{}\" & rmdir \"{}\"\"", exe.display(), dir.display()))
        .current_dir(std::env::temp_dir())
        .creation_flags(SIN_VENTANA)
        .spawn();
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn versiones() {
        let h = "a".repeat(64);
        let t = |v: &str| mas_nueva(&format!("{v} {h}\n"), "1.9.0").is_some();
        assert!(t("1.10.0") && t("2.0.0") && t("1.9.1"));
        assert!(!t("1.9.0") && !t("1.8.9") && !t("nada") && !t("<html>"));
        assert!(mas_nueva("2.0.0 corta", "1.0.0").is_none());
    }

    #[test]
    fn huella() {
        assert_eq!(sha256(b"abc").unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}