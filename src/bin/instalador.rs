#![windows_subsystem = "windows"]
//! Instalador en un solo .exe: lleva dentro el programa y FFmpeg.
//!   sin nada              instala, crea los accesos directos y abre el programa
//!   --actualizar <dir>    solo cambia los archivos de esa carpeta (lo llama el programa)

use std::path::{Path, PathBuf};
use windows::core::{w, Interface, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::Compression::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const EXE: &str = "Recortador de Clips.exe";
const CLAVE: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\RecortadorDeClips");
/// FFmpeg primero: si algo falla, el programa viejo sigue con su versión y lo vuelve a intentar.
static ARCHIVOS: [(&str, &[u8]); 2] = [("ffmpeg.exe", include_bytes!(env!("RECORTADOR_FFMPEG"))), (EXE, include_bytes!(env!("RECORTADOR_PROGRAMA")))];

fn abrir_paquete(d: &[u8]) -> Result<Vec<u8>> {
    let (n, d) = d.split_at(8);
    let mut r = vec![0u8; u64::from_le_bytes(n.try_into().unwrap()) as usize];
    let mut n = 0;
    unsafe {
        let mut h = DECOMPRESSOR_HANDLE::default();
        CreateDecompressor(COMPRESS_ALGORITHM_LZMS, None, &mut h)?;
        Decompress(h, Some(d.as_ptr() as _), d.len(), Some(r.as_mut_ptr() as _), r.len(), Some(&mut n))?;
        CloseDecompressor(h)?;
    }
    r.truncate(n);
    Ok(r)
}

/// Cambia un archivo aunque esté en uso: Windows deja renombrar un .exe abierto, pero no pisarlo.
fn poner(destino: &Path, datos: &[u8]) -> std::io::Result<()> {
    if std::fs::read(destino).is_ok_and(|d| d == datos) {
        return Ok(());
    }
    let con = |s: &str| PathBuf::from(format!("{}{s}", destino.display()));
    let nuevo = con(".nuevo");
    std::fs::write(&nuevo, datos)?;
    let viejo = (0..20).map(|n| con(&format!(".{n}.viejo"))).find(|p| !p.exists() || std::fs::remove_file(p).is_ok()).unwrap_or(con(".viejo"));
    let habia = destino.exists();
    if habia {
        if let Err(e) = std::fs::rename(destino, &viejo) {
            let _ = std::fs::remove_file(&nuevo);
            return Err(e);
        }
    }
    if let Err(e) = std::fs::rename(&nuevo, destino) {
        if habia {
            let _ = std::fs::rename(&viejo, destino);
        }
        let _ = std::fs::remove_file(&nuevo);
        return Err(e);
    }
    // Si sigue abierto no se deja borrar: lo borra el programa al arrancar.
    let _ = std::fs::remove_file(&viejo);
    Ok(())
}

fn poner_todo(dir: &Path) -> std::result::Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("No pude crear {}: {e}", dir.display()))?;
    for (nombre, d) in ARCHIVOS {
        let d = abrir_paquete(d).map_err(|e| format!("El instalador está dañado, descárgalo otra vez: {e}"))?;
        poner(&dir.join(nombre), &d).map_err(|e| format!("No pude guardar {nombre} en {}: {e}", dir.display()))?;
    }
    Ok(())
}

fn leer(nombre: PCWSTR) -> Option<String> {
    let mut b = [0u16; 1024];
    let mut n = 2048;
    unsafe { RegGetValueW(HKEY_CURRENT_USER, CLAVE, nombre, RRF_RT_REG_SZ, None, Some(b.as_mut_ptr() as _), Some(&mut n)).ok().ok()? };
    Some(String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)]))
}

fn texto(nombre: PCWSTR, v: &str) {
    let v: Vec<u16> = v.encode_utf16().chain([0]).collect();
    unsafe { let _ = RegSetKeyValueW(HKEY_CURRENT_USER, CLAVE, nombre, REG_SZ.0, Some(v.as_ptr() as _), v.len() as u32 * 2); }
}

fn numero(nombre: PCWSTR, v: u32) {
    unsafe { let _ = RegSetKeyValueW(HKEY_CURRENT_USER, CLAVE, nombre, REG_DWORD.0, Some(&v as *const _ as _), 4); }
}

/// Para que salga en «Aplicaciones» de Windows y se pueda desinstalar desde ahí.
fn registrar(dir: &Path) {
    let exe = dir.join(EXE).display().to_string();
    texto(w!("DisplayName"), "Recortador de Clips");
    texto(w!("DisplayVersion"), env!("CARGO_PKG_VERSION"));
    texto(w!("DisplayIcon"), &exe);
    texto(w!("InstallLocation"), &dir.display().to_string());
    texto(w!("UninstallString"), &format!("\"{exe}\" --desinstalar"));
    numero(w!("NoModify"), 1);
    numero(w!("NoRepair"), 1);
    numero(w!("EstimatedSize"), ARCHIVOS.iter().map(|a| u64::from_le_bytes(a.1[..8].try_into().unwrap()) as u32 / 1024).sum());
}

unsafe fn acceso(en: &windows::core::GUID, dir: &Path) -> Result<()> {
    let p = SHGetKnownFolderPath(en, KNOWN_FOLDER_FLAG(0), None)?;
    let lnk = PathBuf::from(p.to_string()?).join("Recortador de Clips.lnk");
    CoTaskMemFree(Some(p.0 as _));
    let s: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
    s.SetPath(&HSTRING::from(dir.join(EXE).as_os_str()))?;
    s.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
    s.SetDescription(w!("Recorta y comprime grabaciones"))?;
    s.cast::<IPersistFile>()?.Save(&HSTRING::from(lnk.as_os_str()), true)
}

fn main() {
    let a: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    let actualizar = a.first().is_some_and(|x| x == "--actualizar");
    unsafe {
        // Dos a la vez se pisarían los archivos.
        let _m = CreateMutexW(None, true, w!("RecortadorDeClipsInstalador"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            std::process::exit(2);
        }
        if actualizar {
            let Some(dir) = a.get(1).map(PathBuf::from) else { std::process::exit(3) };
            let bien = poner_todo(&dir).is_ok();
            if bien && leer(w!("InstallLocation")).is_some_and(|d| Path::new(&d) == dir) {
                texto(w!("DisplayVersion"), env!("CARGO_PKG_VERSION"));
            }
            std::process::exit(if bien { 0 } else { 1 });
        }
        // Si ya estaba instalado, en la misma carpeta.
        let dir = leer(w!("InstallLocation")).map(PathBuf::from).filter(|d| d.join(EXE).is_file()).unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Programs").join("Recortador de Clips")
        });
        if let Err(e) = poner_todo(&dir) {
            MessageBoxW(None, &HSTRING::from(e), w!("Recortador de Clips"), MB_ICONERROR);
            std::process::exit(1);
        }
        registrar(&dir);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        for en in [&FOLDERID_Desktop, &FOLDERID_Programs] {
            let _ = acceso(en, &dir);
        }
        ShellExecuteW(None, w!("open"), &HSTRING::from(dir.join(EXE).as_os_str()), None, &HSTRING::from(dir.as_os_str()), SW_SHOWNORMAL);
    }
}