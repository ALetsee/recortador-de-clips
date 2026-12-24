//! Prueba del motor: probar <ffmpeg> <video> <inicio> <fin> <original|peso|completo|mp4> <MB> <cpu|gpu> <carpeta>
#[allow(dead_code)]
#[path = "../src/motor.rs"]
mod motor;
use motor::*;
use std::{path::Path, time::Instant};

pub fn atar(_: &std::process::Child) {}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = Instant::now();
    let info = leer(Path::new(&a[1]), Path::new(&a[2])).unwrap();
    let abrir = t.elapsed().as_millis();
    let (ini, fin) = (tiempo(&a[3]).unwrap(), tiempo(&a[4]).unwrap());
    let modo = match a[5].as_str() { "original" => Modo::Original, "peso" => Modo::Peso, "mp4" => Modo::Mp4, _ => Modo::Completo };
    let mb: f64 = a[6].parse().unwrap();
    let t = Instant::now();
    let r = exportar_en(Path::new(&a[1]), &Pedido { info: info.clone(), a: ini, b: fin, modo, mb, fps: a.get(9).map(|f| f.parse().unwrap()), gpu: a[7] == "gpu" }, &Control::default(), &|_, _| {}, Path::new(&a[8]));
    let s = t.elapsed().as_secs_f32();
    match r {
        Ok((p, n)) => println!("OK leer {abrir} ms | {} {mb} MB {} | {:.2} MB en {s:.1} s | {}", a[5], a[7], n as f64 / MIB, p.display()),
        Err(e) => println!("ERROR {} {mb} MB {} | {e} ({s:.1} s)", a[5], a[7]),
    }
}