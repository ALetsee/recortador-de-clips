//! Dibujo con Direct2D: formas, degradados y textos. Medidas en píxeles a 96 ppp.

use windows::core::{w, Result, HSTRING};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;

pub fn pt(x: f32, y: f32) -> D2D_POINT_2F {
    D2D_POINT_2F { x, y }
}

pub fn rgba(c: u32, a: f32) -> D2D1_COLOR_F {
    let f = |s: u32| (c >> s & 255) as f32 / 255.0;
    D2D1_COLOR_F { r: f(16), g: f(8), b: f(0), a }
}

/// Rectángulo: x, y, ancho, alto.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct R(pub f32, pub f32, pub f32, pub f32);

impl R {
    pub fn d2(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.0, top: self.1, right: self.0 + self.2, bottom: self.1 + self.3 }
    }
    pub fn tiene(&self, x: f32, y: f32) -> bool {
        x >= self.0 && x < self.0 + self.2 && y >= self.1 && y < self.1 + self.3
    }
    pub fn dentro(&self, m: f32) -> R {
        R(self.0 + m, self.1 + m, self.2 - 2.0 * m, self.3 - 2.0 * m)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Al {
    Izq,
    Cen,
    Der,
}

#[derive(Clone, Copy)]
pub enum L {
    Titulo,
    Grande,
    Normal,
    Fuerte,
    Chico,
    ChicoFuerte,
    Mini,
    Cifra,
    CifraGrande,
    Icono,
}

pub struct Lienzo {
    pub rt: ID2D1HwndRenderTarget,
    pub pincel: ID2D1SolidColorBrush,
    dw: IDWriteFactory,
    letras: Vec<IDWriteTextFormat>,
}

impl Lienzo {
    pub unsafe fn new(f: &ID2D1Factory, dw: &IDWriteFactory, hwnd: HWND, w: u32, h: u32, dpi: f32) -> Result<Lienzo> {
        let rt = f.CreateHwndRenderTarget(
            &D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE },
                dpiX: dpi,
                dpiY: dpi,
                ..Default::default()
            },
            &D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd, pixelSize: D2D_SIZE_U { width: w.max(1), height: h.max(1) }, presentOptions: D2D1_PRESENT_OPTIONS_NONE },
        )?;
        let pincel = rt.CreateSolidColorBrush(&rgba(0, 1.0), None)?;
        let mut letras = Vec::new();
        // En el mismo orden que `L`.
        for (cara, tam, peso) in [
            (w!("Segoe UI"), 20.0, 600), (w!("Segoe UI"), 18.0, 600), (w!("Segoe UI"), 14.0, 400), (w!("Segoe UI"), 14.0, 600),
            (w!("Segoe UI"), 12.5, 400), (w!("Segoe UI"), 12.5, 600), (w!("Segoe UI"), 11.0, 400),
            (w!("Bahnschrift"), 21.0, 500), (w!("Bahnschrift"), 34.0, 500),
            (w!("Segoe MDL2 Assets"), 15.0, 400),
        ] {
            let t = dw.CreateTextFormat(cara, None, DWRITE_FONT_WEIGHT(peso), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, tam, w!("es"))?;
            let sobra = dw.CreateEllipsisTrimmingSign(&t)?;
            t.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &sobra)?;
            letras.push(t);
        }
        Ok(Lienzo { rt, pincel, dw: dw.clone(), letras })
    }

    pub fn color(&self, c: u32, a: f32) {
        unsafe { self.pincel.SetColor(&rgba(c, a)) }
    }
    pub fn caja(&self, r: R, radio: f32, c: u32, a: f32) {
        self.color(c, a);
        unsafe { self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2(), radiusX: radio, radiusY: radio }, &self.pincel) }
    }
    pub fn borde(&self, r: R, radio: f32, c: u32, a: f32, grueso: f32) {
        self.color(c, a);
        let r = r.dentro(grueso / 2.0);
        unsafe { self.rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2(), radiusX: radio, radiusY: radio }, &self.pincel, grueso, None) }
    }
    pub fn elipse(&self, x: f32, y: f32, rx: f32, ry: f32, c: u32, a: f32) {
        self.color(c, a);
        unsafe { self.rt.FillEllipse(&D2D1_ELLIPSE { point: pt(x, y), radiusX: rx, radiusY: ry }, &self.pincel) }
    }
    pub fn circulo(&self, x: f32, y: f32, r: f32, c: u32, a: f32) {
        self.elipse(x, y, r, r, c, a)
    }
    pub fn linea(&self, x0: f32, y0: f32, x1: f32, y1: f32, c: u32, a: f32, grueso: f32) {
        self.color(c, a);
        unsafe { self.rt.DrawLine(pt(x0, y0), pt(x1, y1), &self.pincel, grueso, None) }
    }

    unsafe fn tramos(&self, p: &[(f32, u32, f32)]) -> Result<ID2D1GradientStopCollection> {
        let g: Vec<_> = p.iter().map(|&(position, c, a)| D2D1_GRADIENT_STOP { position, color: rgba(c, a) }).collect();
        self.rt.CreateGradientStopCollection(&g, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)
    }
    /// Degradado de arriba abajo.
    pub fn degradado(&self, r: D2D_RECT_F, radio: f32, p: &[(f32, u32, f32)]) {
        unsafe {
            let Ok(t) = self.tramos(p) else { return };
            let d = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: pt(0.0, r.top), endPoint: pt(0.0, r.bottom) };
            if let Ok(b) = self.rt.CreateLinearGradientBrush(&d, None, &t) {
                self.rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: radio, radiusY: radio }, &b);
            }
        }
    }

    /// Figura cerrada con un degradado de `y0` a `y1`.
    pub fn poligono(&self, p: &[(f32, f32)], y0: f32, y1: f32, c0: u32, c1: u32) {
        let _: Result<()> = (|| unsafe {
            let g = self.rt.GetFactory()?.CreatePathGeometry()?;
            let s = g.Open()?;
            s.BeginFigure(pt(p[0].0, p[0].1), D2D1_FIGURE_BEGIN_FILLED);
            for q in &p[1..] {
                s.AddLine(pt(q.0, q.1));
            }
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            s.Close()?;
            let d = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: pt(0.0, y0), endPoint: pt(0.0, y1) };
            let b = self.rt.CreateLinearGradientBrush(&d, None, &self.tramos(&[(0.0, c0, 1.0), (1.0, c1, 1.0)])?)?;
            self.rt.FillGeometry(&g, &b, None);
            Ok(())
        })();
    }

    /// Texto en una línea, centrado en vertical y con puntos suspensivos si no cabe.
    pub fn texto(&self, s: &str, r: R, l: L, c: u32, a: f32, al: Al) {
        self.escribir(s, r, l, c, a, al, false)
    }
    /// Texto en varias líneas, desde arriba.
    pub fn parrafo(&self, s: &str, r: R, l: L, c: u32, a: f32, al: Al) {
        self.escribir(s, r, l, c, a, al, true)
    }
    fn escribir(&self, s: &str, r: R, l: L, c: u32, a: f32, al: Al, varias: bool) {
        let f = &self.letras[l as usize];
        let t: Vec<u16> = s.encode_utf16().collect();
        self.color(c, a);
        unsafe {
            let _ = f.SetTextAlignment(match al {
                Al::Izq => DWRITE_TEXT_ALIGNMENT_LEADING,
                Al::Cen => DWRITE_TEXT_ALIGNMENT_CENTER,
                Al::Der => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = f.SetParagraphAlignment(if varias { DWRITE_PARAGRAPH_ALIGNMENT_NEAR } else { DWRITE_PARAGRAPH_ALIGNMENT_CENTER });
            let _ = f.SetWordWrapping(if varias { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP });
            self.rt.DrawText(&t, f, &r.d2(), &self.pincel, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
        }
    }
    pub fn ancho(&self, s: &str, l: L) -> f32 {
        unsafe {
            let f = &self.letras[l as usize];
            let _ = f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let mut m = DWRITE_TEXT_METRICS::default();
            let t = HSTRING::from(s);
            match self.dw.CreateTextLayout(t.as_wide(), f, 9999.0, 99.0) {
                Ok(d) if d.GetMetrics(&mut m).is_ok() => m.widthIncludingTrailingWhitespace,
                _ => 0.0,
            }
        }
    }
    pub fn imagen(&self, w: u32, h: u32, bgra: &[u8]) -> Result<ID2D1Bitmap> {
        unsafe {
            self.rt.CreateBitmap(
                D2D_SIZE_U { width: w, height: h },
                Some(bgra.as_ptr() as _),
                w * 4,
                &D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_IGNORE }, dpiX: 96.0, dpiY: 96.0 },
            )
        }
    }
    /// Dibuja `b` entera dentro de `r`, sin deformarla.
    pub fn poner(&self, b: &ID2D1Bitmap, r: R) {
        unsafe {
            let s = b.GetSize();
            let k = (r.2 / s.width).min(r.3 / s.height);
            let (w, h) = (s.width * k, s.height * k);
            let q = R(r.0 + (r.2 - w) / 2.0, r.1 + (r.3 - h) / 2.0, w, h).d2();
            self.rt.DrawBitmap(b, Some(&q), 1.0, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, None);
        }
    }
}
