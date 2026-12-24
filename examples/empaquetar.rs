//! Comprime un archivo para llevarlo dentro del instalador: empaquetar <entrada> <salida>
use windows::Win32::Storage::Compression::*;

fn main() -> windows::core::Result<()> {
    let a: Vec<String> = std::env::args().collect();
    let d = std::fs::read(&a[1]).expect("no pude leer la entrada");
    let mut r = vec![0u8; d.len() + 65536];
    let mut n = 0;
    unsafe {
        let mut h = COMPRESSOR_HANDLE::default();
        CreateCompressor(COMPRESS_ALGORITHM_LZMS, None, &mut h)?;
        // Un solo bloque: comprime más.
        let bloque = (d.len() as u32).clamp(1 << 20, 64 << 20);
        SetCompressorInformation(h, COMPRESS_INFORMATION_CLASS_BLOCK_SIZE, &bloque as *const _ as _, 4)?;
        Compress(h, Some(d.as_ptr() as _), d.len(), Some(r.as_mut_ptr() as _), r.len(), &mut n)?;
        CloseCompressor(h)?;
    }
    // Delante va el tamaño original.
    let mut o = (d.len() as u64).to_le_bytes().to_vec();
    o.extend_from_slice(&r[..n]);
    std::fs::write(&a[2], &o).expect("no pude escribir la salida");
    println!("{} -> {} bytes", d.len(), o.len());
    Ok(())
}