//! Prueba del reproductor sin sonido: repro <video> [segundo]. Cuenta qué avisa Windows y cuánto tarda.
#[allow(dead_code)]
#[path = "../src/video.rs"]
mod video;
use std::time::Instant;
use windows::core::w;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::WindowsAndMessaging::*;

fn main() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let a: Vec<String> = std::env::args().collect();
        let h = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("Static"), w!("repro"), WS_POPUP | WS_VISIBLE, 0, 0, 640, 360, None, None, None, None).unwrap();
        let mut p = match video::Player::new(h, h) {
            Ok(p) => p,
            Err(e) => return println!("new: {e:?}"),
        };
        p.volumen(0.0, true);
        let t = Instant::now();
        println!("abrir: {:?}", p.abrir(std::path::Path::new(&a[1])));
        let ir: f64 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(0.0);
        let (mut m, mut fase, mut t2) = (MSG::default(), 0, Instant::now());
        while t.elapsed().as_secs() < 8 {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == video::WM_VIDEO {
                    let e = m.wParam.0 as i32;
                    if e != MF_MEDIA_ENGINE_EVENT_TIMEUPDATE.0 && e != MF_MEDIA_ENGINE_EVENT_PROGRESS.0 {
                        println!("{:>5} ms evento {e} dato {:#x}", t.elapsed().as_millis(), m.lParam.0);
                    }
                    if e == MF_MEDIA_ENGINE_EVENT_CANPLAY.0 && fase == 0 {
                        println!("duración {}", p.duracion());
                        fase = 1;
                        t2 = Instant::now();
                        p.ir(ir);
                    } else if e == MF_MEDIA_ENGINE_EVENT_SEEKED.0 {
                        p.llegado();
                        println!("salto a {:.3} en {} ms", p.pos(), t2.elapsed().as_millis());
                        if fase == 1 { fase = 2; p.play(); t2 = Instant::now(); }
                    }
                }
                DispatchMessageW(&m);
            }
            if fase == 2 && t2.elapsed().as_secs() >= 2 {
                println!("tras {:.2} s reproduciendo: posición {:.3}", t2.elapsed().as_secs_f32(), p.pos());
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        p.cerrar();
    }
}