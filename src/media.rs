//! Use installed Windows decoders on a worker, never a web view.
use std::path::Path;
use windows::{
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Graphics::Imaging::*,
    Storage::{
        StorageFile,
        Streams::{IRandomAccessStream, InMemoryRandomAccessStream},
    },
    Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
    core::{Error, HSTRING, Interface, Result},
};

pub struct Picture {
    pub w: i32,
    pub h: i32,
    pub data: Vec<u8>,
    pub page: u32,
    pub pages: u32,
    pub label: String,
}
pub fn supports(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|s| s.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase()
            .as_str(),
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "tif" | "tiff" | "webp" | "heic" | "pdf"
    )
}
pub fn load(path: &Path, request: u32) -> std::result::Result<Picture, String> {
    // This thread owns the apartment and releases all WinRT objects before shutdown.
    unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|e| e.to_string())?;
    let result = decode(path, request).map_err(|e| e.to_string());
    unsafe { RoUninitialize() };
    result
}
fn white_background(mut pixels: Vec<u8>) -> Vec<u8> {
    // StretchDIBits ignores alpha. Composite premultiplied BGRA before drawing.
    for px in pixels.chunks_exact_mut(4) {
        let extra = 255 - px[3];
        for channel in &mut px[..3] {
            *channel = channel.saturating_add(extra)
        }
        px[3] = 255;
    }
    pixels
}
#[test]
fn transparency() {
    assert_eq!(
        white_background(vec![0, 0, 0, 0, 0, 0, 0, 255, 1, 2, 3, 200]),
        [255, 255, 255, 255, 0, 0, 0, 255, 56, 57, 58, 255]
    );
}
fn check(ok: bool) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(Error::new(
            windows::core::HRESULT(0x80070057u32 as i32),
            "Invalid dimensions or pixel count",
        ))
    }
}
fn decode(path: &Path, request: u32) -> Result<Picture> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str()))?.join()?;
    let pdf = path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("pdf"));
    let mut pages = 1;
    let mut page = 0;
    let input: IRandomAccessStream = if pdf {
        let doc = PdfDocument::LoadFromFileAsync(&file)?.join()?;
        pages = doc.PageCount()?;
        check(pages > 0)?;
        page = request.min(pages - 1);
        let p = doc.GetPage(page)?;
        let dim = p.Size()?;
        check(
            dim.Width > 0.0 && dim.Height > 0.0 && dim.Width.is_finite() && dim.Height.is_finite(),
        )?;
        let scale = 1800. / dim.Width.max(dim.Height);
        let opt = PdfPageRenderOptions::new()?;
        opt.SetDestinationWidth(((dim.Width * scale) as u32).max(1))?;
        opt.SetDestinationHeight(((dim.Height * scale) as u32).max(1))?;
        let buffer = InMemoryRandomAccessStream::new()?;
        p.RenderWithOptionsToStreamAsync(&buffer, &opt)?.join()?;
        p.Close()?;
        buffer.Seek(0)?;
        buffer.cast()?
    } else {
        file.OpenReadAsync()?.join()?.cast()?
    };
    let d = BitmapDecoder::CreateAsync(&input)?.join()?;
    let (x, y) = (d.PixelWidth()?, d.PixelHeight()?);
    check(x > 0 && y > 0 && u64::from(x) * u64::from(y) <= 120_000_000)?;
    let scale = (2048. / x.max(y) as f64).min(1.0);
    let (w, h) = (
        ((x as f64 * scale).round() as u32).max(1),
        ((y as f64 * scale).round() as u32).max(1),
    );
    let t = BitmapTransform::new()?;
    t.SetScaledWidth(w)?;
    t.SetScaledHeight(h)?;
    t.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    let data = d
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &t,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?
        .DetachPixelData()?;
    let (ow, oh) = (d.OrientedPixelWidth()?, d.OrientedPixelHeight()?);
    let (w, h) = if ow == y && x != y { (h, w) } else { (w, h) };
    check(data.len() == w as usize * h as usize * 4)?;
    Ok(Picture {
        w: w as i32,
        h: h as i32,
        data: white_background(data.to_vec()),
        page,
        pages,
        label: if pdf {
            format!("Page {} of {pages}", page + 1)
        } else {
            format!("{ow} × {oh} px")
        },
    })
}
