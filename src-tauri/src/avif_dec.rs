use image::{DynamicImage, GrayImage, ImageBuffer, Luma, Rgb, RgbImage, Rgba, RgbaImage};
use rav1d::include::dav1d::{
    data::Dav1dData,
    dav1d::{Dav1dContext, Dav1dSettings},
    headers::{
        DAV1D_MC_BT2020_CL, DAV1D_MC_BT2020_NCL, DAV1D_MC_BT470BG, DAV1D_MC_BT601, DAV1D_MC_BT709,
        DAV1D_MC_CHROMAT_CL, DAV1D_MC_CHROMAT_NCL, DAV1D_MC_FCC, DAV1D_MC_ICTCP, DAV1D_MC_IDENTITY,
        DAV1D_MC_SMPTE2085, DAV1D_MC_SMPTE240, DAV1D_MC_SMPTE_YCGCO, DAV1D_PIXEL_LAYOUT_I400,
        DAV1D_PIXEL_LAYOUT_I420, DAV1D_PIXEL_LAYOUT_I422, DAV1D_PIXEL_LAYOUT_I444,
    },
    picture::Dav1dPicture,
};
use rav1d::src::lib::{
    dav1d_close, dav1d_data_create, dav1d_data_unref, dav1d_default_settings, dav1d_get_picture,
    dav1d_open, dav1d_picture_unref, dav1d_send_data,
};
use rav1d::Dav1dResult;
use std::borrow::Cow;
use std::ffi::c_uint;
use std::io::Cursor;
use std::marker::PhantomData;
use std::mem::MaybeUninit;
use std::ptr::{self, NonNull};
use yuv::{YuvPlanarImage, YuvRange, YuvStandardMatrix};

const MAX_AVIF_DIM: u32 = 32_768;
const MAX_AVIF_PIXELS: u64 = 100_000_000;

/// Lightweight container check for ISO-BMFF AVIF/AVIS magic brands (`ftypavif` / `ftypavis`).
pub fn is_avif_bytes(bytes: &[u8]) -> bool {
    if bytes.len() < 12 || &bytes[4..8] != b"ftyp" {
        return false;
    }
    let header_end = bytes.len().min(64);
    if &bytes[8..12] == b"avif" || &bytes[8..12] == b"avis" {
        return true;
    }
    bytes[16..header_end]
        .as_chunks::<4>()
        .0
        .iter()
        .any(|brand| brand == b"avif" || brand == b"avis")
}

/// Inspects AV1 sequence headers inside an AVIF container without decoding pixels.
pub fn probe_avif_dimensions(bytes: &[u8]) -> Result<(u32, u32), String> {
    let mut reader = Cursor::new(bytes);
    let avif = avif_parse::read_avif(&mut reader)
        .map_err(|e| format!("Failed to parse AVIF container: {e}"))?;
    let meta = avif
        .primary_item_metadata()
        .map_err(|e| format!("Failed to parse AVIF sequence header: {e}"))?;
    let w = meta.max_frame_width.get();
    let h = meta.max_frame_height.get();
    validate_dimensions(w, h)?;
    Ok((w, h))
}

/// Decodes a still AVIF image purely in Rust via `avif-parse` + `rav1d` + `yuv`.
pub fn decode_avif_bytes(bytes: &[u8]) -> Result<DynamicImage, String> {
    let mut reader = Cursor::new(bytes);
    let mut avif = avif_parse::read_avif(&mut reader)
        .map_err(|e| format!("Failed to parse AVIF container: {e}"))?;
    let meta = avif
        .primary_item_metadata()
        .map_err(|e| format!("Failed to parse AVIF sequence header: {e}"))?;
    validate_dimensions(meta.max_frame_width.get(), meta.max_frame_height.get())?;

    let threads = std::thread::available_parallelism()
        .map_or(2, |n| n.get())
        .clamp(1, 4);
    let mut decoder = Rav1dDecoder::new(threads)?;

    let primary_item = std::mem::take(&mut avif.primary_item);
    let has_alpha = avif.alpha_item.is_some();

    let (mut img, color_mc) = {
        let color = decoder.decode_frame(&primary_item)?;
        let (w, h) = color.dimensions()?;
        validate_dimensions(w, h)?;
        let mc = color
            .matrix_coefficients()
            .unwrap_or(MatrixCoefficients::Identity);
        let decoded = convert_color_frame(&color, has_alpha)?;
        (decoded, mc)
    };
    drop(primary_item);

    if let Some(alpha_item) = avif.alpha_item.take() {
        let alpha = decoder.decode_frame(&alpha_item)?;
        drop(alpha_item);
        if let Some(alpha_mc) = alpha.matrix_coefficients() {
            if alpha_mc != MatrixCoefficients::Identity && alpha_mc != color_mc {
                return Err("Unsupported AVIF alpha channel with mismatched color info".to_string());
            }
        }
        apply_alpha_frame(&mut img, &alpha, avif.premultiplied_alpha)?;
    } else if has_alpha {
        return Err("AVIF alpha channel missing".to_string());
    }

    Ok(img)
}

fn validate_dimensions(w: u32, h: u32) -> Result<(), String> {
    if w == 0 || h == 0 {
        return Err("AVIF image has zero dimensions".to_string());
    }
    if w > MAX_AVIF_DIM || h > MAX_AVIF_DIM {
        return Err(format!(
            "AVIF dimensions {w}x{h} exceed limit of {MAX_AVIF_DIM}px"
        ));
    }
    if (w as u64).saturating_mul(h as u64) > MAX_AVIF_PIXELS {
        return Err(format!(
            "AVIF pixel count {}x{} exceeds {MAX_AVIF_PIXELS} limit",
            w, h
        ));
    }
    Ok(())
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum ChromaSampling {
    Cs420,
    Cs422,
    Cs444,
    Monochrome,
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum Range {
    Limited,
    Full,
}

#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd)]
enum Depth {
    Depth8 = 8,
    Depth10 = 10,
    Depth12 = 12,
    Depth16 = 16,
}

impl Depth {
    const fn bits(self) -> u32 {
        self as u32
    }
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum MatrixCoefficients {
    Identity,
    BT709,
    Fcc,
    BT470BG,
    BT601,
    SMPTE240,
    YCgCo,
    BT2020NCL,
    Unsupported,
}

#[derive(Debug, Copy, Clone, PartialEq)]
enum Conversion {
    Gbr,
    YCgCo,
    Matrix(YuvStandardMatrix),
}

struct PlaneView<'a, T> {
    buf: &'a [T],
    width: usize,
    height: usize,
    stride: usize,
}

struct Rav1dDecoder {
    ctx: Option<Dav1dContext>,
    picture: Option<Dav1dPicture>,
}

impl Rav1dDecoder {
    fn new(threads: usize) -> Result<Self, String> {
        unsafe {
            let mut settings = MaybeUninit::<Dav1dSettings>::uninit();
            dav1d_default_settings(NonNull::from(&mut settings).cast());
            let settings = settings.assume_init_mut();
            settings.n_threads = threads.clamp(1, 256) as _;
            settings.max_frame_delay = 1;
            settings.apply_grain = 1;
            settings.frame_size_limit = MAX_AVIF_PIXELS as c_uint;

            let mut ctx = None;
            let res = dav1d_open(Some(NonNull::from(&mut ctx)), Some(NonNull::from(settings)));
            err_if_failed(res)?;
            Ok(Self { ctx, picture: None })
        }
    }

    fn decode_frame<'a>(&'a mut self, av1_data: &[u8]) -> Result<FrameTempRef<'a>, String> {
        let ctx = self.ctx.ok_or_else(|| "AVIF decoder closed".to_string())?;
        let pic = unsafe { Self::decode_av1_data(ctx, av1_data) }?;
        if let Some(old) = &mut self.picture {
            unsafe { dav1d_picture_unref(Some(NonNull::from(old))) };
        }
        Ok(FrameTempRef(self.picture.insert(pic), PhantomData))
    }

    unsafe fn decode_av1_data(ctx: Dav1dContext, av1_data: &[u8]) -> Result<Dav1dPicture, String> {
        let mut data = Dav1dData::default();
        let mut last_pic = None;

        let send_res = (|| -> Result<(), String> {
            let buf = dav1d_data_create(Some(NonNull::from(&mut data)), av1_data.len());
            let Some(buf) = NonNull::new(buf) else {
                return Err("Out of memory allocating AV1 decode buffer".to_string());
            };
            ptr::copy_nonoverlapping(av1_data.as_ptr(), buf.as_ptr(), av1_data.len());

            loop {
                let res = dav1d_send_data(Some(ctx), Some(NonNull::from(&mut data)));
                if res.0 == 0 {
                    return Ok(());
                }
                let mut pending = Dav1dPicture::default();
                let drain_res = dav1d_get_picture(Some(ctx), Some(NonNull::from(&mut pending)));
                if drain_res.0 != 0 {
                    dav1d_picture_unref(Some(NonNull::from(&mut pending)));
                    return err_if_failed(res);
                }
                if let Some(mut prev) = last_pic.replace(pending) {
                    dav1d_picture_unref(Some(NonNull::from(&mut prev)));
                }
            }
        })();

        dav1d_data_unref(Some(NonNull::from(&mut data)));
        send_res?;

        loop {
            let mut pic = Dav1dPicture::default();
            let res = dav1d_get_picture(Some(ctx), Some(NonNull::from(&mut pic)));
            if res.0 != 0 {
                dav1d_picture_unref(Some(NonNull::from(&mut pic)));
                if let Some(pic) = last_pic {
                    return Ok(pic);
                }
                err_if_failed(res)?;
                return Err("No AV1 frame decoded".to_string());
            }
            if let Some(mut prev) = last_pic.replace(pic) {
                dav1d_picture_unref(Some(NonNull::from(&mut prev)));
            }
        }
    }
}

impl Drop for Rav1dDecoder {
    fn drop(&mut self) {
        if let Some(pic) = &mut self.picture {
            unsafe { dav1d_picture_unref(Some(NonNull::from(pic))) };
        }
        unsafe { dav1d_close(Some(NonNull::from(&mut self.ctx))) };
    }
}

fn err_if_failed(res: Dav1dResult) -> Result<(), String> {
    if res.0 == 0 {
        Ok(())
    } else {
        Err(format!("AV1 decode error ({})", res.0.unsigned_abs()))
    }
}

struct FrameTempRef<'a>(&'a Dav1dPicture, PhantomData<&'a mut Rav1dDecoder>);

impl FrameTempRef<'_> {
    fn dimensions(&self) -> Result<(u32, u32), String> {
        let w = u32::try_from(self.0.p.w).map_err(|_| "Invalid decoded AV1 width".to_string())?;
        let h = u32::try_from(self.0.p.h).map_err(|_| "Invalid decoded AV1 height".to_string())?;
        Ok((w, h))
    }

    fn chroma_sampling(&self) -> Result<ChromaSampling, String> {
        match self.0.p.layout {
            DAV1D_PIXEL_LAYOUT_I400 => Ok(ChromaSampling::Monochrome),
            DAV1D_PIXEL_LAYOUT_I420 => Ok(ChromaSampling::Cs420),
            DAV1D_PIXEL_LAYOUT_I422 => Ok(ChromaSampling::Cs422),
            DAV1D_PIXEL_LAYOUT_I444 => Ok(ChromaSampling::Cs444),
            _ => Err("Unsupported AV1 pixel layout".to_string()),
        }
    }

    fn depth(&self) -> Result<Depth, String> {
        match self.0.p.bpc {
            8 => Ok(Depth::Depth8),
            10 => Ok(Depth::Depth10),
            12 => Ok(Depth::Depth12),
            16 => Ok(Depth::Depth16),
            bpc => Err(format!("Unsupported AV1 bit depth: {bpc}")),
        }
    }

    fn seq_hdr(&self) -> Option<&rav1d::include::dav1d::headers::Dav1dSequenceHeader> {
        Some(unsafe { self.0.seq_hdr?.as_ref() })
    }

    fn matrix_coefficients(&self) -> Option<MatrixCoefficients> {
        Some(match self.seq_hdr()?.mtrx {
            DAV1D_MC_IDENTITY => MatrixCoefficients::Identity,
            DAV1D_MC_BT709 => MatrixCoefficients::BT709,
            DAV1D_MC_FCC => MatrixCoefficients::Fcc,
            DAV1D_MC_BT470BG => MatrixCoefficients::BT470BG,
            DAV1D_MC_BT601 => MatrixCoefficients::BT601,
            DAV1D_MC_SMPTE240 => MatrixCoefficients::SMPTE240,
            DAV1D_MC_SMPTE_YCGCO => MatrixCoefficients::YCgCo,
            DAV1D_MC_BT2020_NCL | DAV1D_MC_BT2020_CL => MatrixCoefficients::BT2020NCL,
            DAV1D_MC_SMPTE2085 | DAV1D_MC_CHROMAT_NCL | DAV1D_MC_CHROMAT_CL | DAV1D_MC_ICTCP => {
                MatrixCoefficients::Unsupported
            }
            _ => return None,
        })
    }

    fn range(&self) -> Range {
        match self.seq_hdr() {
            Some(hdr) if hdr.color_range != 0 => Range::Full,
            _ => Range::Limited,
        }
    }

    unsafe fn plane_u8(&self, plane_n: usize) -> Result<PlaneView<'_, u8>, String> {
        self.plane_typed::<u8>(plane_n, 1)
    }

    unsafe fn plane_u16_bytes(&self, plane_n: usize) -> Result<PlaneView<'_, [u8; 2]>, String> {
        self.plane_typed::<[u8; 2]>(plane_n, 2)
    }

    unsafe fn plane_typed<T: Copy>(
        &self,
        plane_n: usize,
        pixel_bytes: usize,
    ) -> Result<PlaneView<'_, T>, String> {
        let Some(plane) = self.0.data[plane_n] else {
            return Err("Missing AV1 image plane".to_string());
        };
        let (ss_hor, ss_ver) = match (plane_n != 0, self.0.p.layout) {
            (false, _) | (true, DAV1D_PIXEL_LAYOUT_I444) => (0usize, 0usize),
            (true, DAV1D_PIXEL_LAYOUT_I420) => (1, 1),
            (true, DAV1D_PIXEL_LAYOUT_I422) => (1, 0),
            _ => return Err("Unsupported AV1 plane subsampling".to_string()),
        };

        let w = (self.0.p.w as usize + ss_hor) >> ss_hor;
        let h = (self.0.p.h as usize + ss_ver) >> ss_ver;
        let stride_bytes = self.0.stride[usize::from(plane_n != 0)];
        if stride_bytes <= 0 || (stride_bytes as usize) & (pixel_bytes - 1) != 0 {
            return Err("Invalid AV1 plane stride".to_string());
        }
        let stride = stride_bytes as usize / pixel_bytes;
        if stride < w || w == 0 || h == 0 {
            return Err("Invalid AV1 plane dimensions".to_string());
        }
        let total = stride
            .checked_mul(h)
            .ok_or_else(|| "AV1 plane size overflow".to_string())?;
        let buf = std::slice::from_raw_parts(plane.as_ptr().cast::<T>(), total);
        Ok(PlaneView {
            buf,
            width: w,
            height: h,
            stride,
        })
    }
}

fn plane_align_to_u16<'a>(plane: PlaneView<'a, [u8; 2]>) -> (Cow<'a, [u16]>, usize) {
    match bytemuck::try_cast_slice(plane.buf) {
        Ok(samples) => (Cow::Borrowed(samples), plane.stride),
        Err(_) => {
            let aligned: Vec<u16> = plane
                .buf
                .iter()
                .map(|pair| u16::from_ne_bytes(*pair))
                .collect();
            (Cow::Owned(aligned), plane.stride)
        }
    }
}

fn to_yuv_range(range: Range) -> YuvRange {
    match range {
        Range::Full => YuvRange::Full,
        Range::Limited => YuvRange::Limited,
    }
}

fn select_conversion(mc: MatrixCoefficients) -> Result<Conversion, String> {
    match mc {
        MatrixCoefficients::Identity => Ok(Conversion::Gbr),
        MatrixCoefficients::YCgCo => Ok(Conversion::YCgCo),
        MatrixCoefficients::BT709 => Ok(Conversion::Matrix(YuvStandardMatrix::Bt709)),
        MatrixCoefficients::Fcc => Ok(Conversion::Matrix(YuvStandardMatrix::Fcc)),
        MatrixCoefficients::BT470BG | MatrixCoefficients::BT601 => {
            Ok(Conversion::Matrix(YuvStandardMatrix::Bt601))
        }
        MatrixCoefficients::SMPTE240 => Ok(Conversion::Matrix(YuvStandardMatrix::Smpte240)),
        MatrixCoefficients::BT2020NCL => Ok(Conversion::Matrix(YuvStandardMatrix::Bt2020)),
        MatrixCoefficients::Unsupported => {
            Err("Unsupported AV1 color matrix coefficients".to_string())
        }
    }
}

fn luma8(v: u8, range: Range) -> u8 {
    (luma16(u16::from(v), Depth::Depth8, range) >> 8) as u8
}

fn luma16(v: u16, depth: Depth, range: Range) -> u16 {
    let bits = depth.bits();
    let (min, span) = match range {
        Range::Full => (0u32, (1u32 << bits) - 1),
        Range::Limited => (16u32 << (bits - 8), 219u32 << (bits - 8)),
    };
    let clamped = u32::from(v).saturating_sub(min).min(span);
    ((clamped * 65535 + span / 2) / span) as u16
}

fn convert_color_frame(frame: &FrameTempRef<'_>, has_alpha: bool) -> Result<DynamicImage, String> {
    let chroma = frame.chroma_sampling()?;
    let depth = frame.depth()?;
    let range_kind = frame.range();
    let yuv_range = to_yuv_range(range_kind);
    let mc = frame
        .matrix_coefficients()
        .unwrap_or(MatrixCoefficients::BT601);

    match (chroma, depth) {
        (ChromaSampling::Monochrome, Depth::Depth8) => {
            let y = unsafe { frame.plane_u8(0)? };
            let (w, h) = (y.width as u32, y.height as u32);
            if has_alpha {
                let mut out = Vec::with_capacity(y.width * y.height * 4);
                for row_idx in 0..y.height {
                    let row = &y.buf[row_idx * y.stride..row_idx * y.stride + y.width];
                    for &px in row {
                        let g = luma8(px, range_kind);
                        out.extend_from_slice(&[g, g, g, 0]);
                    }
                }
                RgbaImage::from_raw(w, h, out)
                    .map(DynamicImage::ImageRgba8)
                    .ok_or_else(|| "Failed to construct monochrome RGBA8 AVIF".to_string())
            } else {
                let mut out = Vec::with_capacity(y.width * y.height);
                for row_idx in 0..y.height {
                    let row = &y.buf[row_idx * y.stride..row_idx * y.stride + y.width];
                    for &px in row {
                        out.push(luma8(px, range_kind));
                    }
                }
                GrayImage::from_raw(w, h, out)
                    .map(DynamicImage::ImageLuma8)
                    .ok_or_else(|| "Failed to construct Luma8 AVIF".to_string())
            }
        }
        (ChromaSampling::Monochrome, depth) => {
            let y = unsafe { frame.plane_u16_bytes(0)? };
            let (w, h) = (y.width as u32, y.height as u32);
            if has_alpha {
                let mut out = Vec::with_capacity(y.width * y.height * 4);
                for row_idx in 0..y.height {
                    let row = &y.buf[row_idx * y.stride..row_idx * y.stride + y.width];
                    for &pair in row {
                        let g = luma16(u16::from_ne_bytes(pair), depth, range_kind);
                        out.extend_from_slice(&[g, g, g, 0]);
                    }
                }
                ImageBuffer::<Rgba<u16>, Vec<u16>>::from_raw(w, h, out)
                    .map(DynamicImage::ImageRgba16)
                    .ok_or_else(|| "Failed to construct monochrome RGBA16 AVIF".to_string())
            } else {
                let mut out = Vec::with_capacity(y.width * y.height);
                for row_idx in 0..y.height {
                    let row = &y.buf[row_idx * y.stride..row_idx * y.stride + y.width];
                    for &pair in row {
                        out.push(luma16(u16::from_ne_bytes(pair), depth, range_kind));
                    }
                }
                ImageBuffer::<Luma<u16>, Vec<u16>>::from_raw(w, h, out)
                    .map(DynamicImage::ImageLuma16)
                    .ok_or_else(|| "Failed to construct Luma16 AVIF".to_string())
            }
        }
        (_, Depth::Depth8) => {
            let y = unsafe { frame.plane_u8(0)? };
            let u = unsafe { frame.plane_u8(1)? };
            let v = unsafe { frame.plane_u8(2)? };
            let conv = select_conversion(mc)?;
            let w = y.width as u32;
            let h = y.height as u32;
            let planar = YuvPlanarImage {
                y_plane: y.buf,
                y_stride: y.stride as u32,
                u_plane: u.buf,
                u_stride: u.stride as u32,
                v_plane: v.buf,
                v_stride: v.stride as u32,
                width: w,
                height: h,
            };
            let channels = if has_alpha { 4 } else { 3 };
            let mut dst = vec![0u8; y.width * y.height * channels];
            convert_yuv8(
                &planar,
                &mut dst,
                w * channels as u32,
                chroma,
                conv,
                yuv_range,
                has_alpha,
            )?;
            if has_alpha {
                RgbaImage::from_raw(w, h, dst)
                    .map(DynamicImage::ImageRgba8)
                    .ok_or_else(|| "Failed to construct RGBA8 AVIF".to_string())
            } else {
                RgbImage::from_raw(w, h, dst)
                    .map(DynamicImage::ImageRgb8)
                    .ok_or_else(|| "Failed to construct RGB8 AVIF".to_string())
            }
        }
        (_, depth) => {
            let y = unsafe { frame.plane_u16_bytes(0)? };
            let u = unsafe { frame.plane_u16_bytes(1)? };
            let v = unsafe { frame.plane_u16_bytes(2)? };
            let conv = select_conversion(mc)?;
            let w = y.width as u32;
            let h = y.height as u32;
            let (y_buf, y_stride) = plane_align_to_u16(y);
            let (u_buf, u_stride) = plane_align_to_u16(u);
            let (v_buf, v_stride) = plane_align_to_u16(v);
            let planar = YuvPlanarImage {
                y_plane: &y_buf,
                y_stride: y_stride as u32,
                u_plane: &u_buf,
                u_stride: u_stride as u32,
                v_plane: &v_buf,
                v_stride: v_stride as u32,
                width: w,
                height: h,
            };
            let channels = if has_alpha { 4 } else { 3 };
            let mut dst = vec![0u16; (w as usize) * (h as usize) * channels];
            convert_yuv16(
                &planar,
                &mut dst,
                w * channels as u32,
                chroma,
                depth,
                conv,
                yuv_range,
                has_alpha,
            )?;
            if has_alpha {
                ImageBuffer::<Rgba<u16>, Vec<u16>>::from_raw(w, h, dst)
                    .map(DynamicImage::ImageRgba16)
                    .ok_or_else(|| "Failed to construct RGBA16 AVIF".to_string())
            } else {
                ImageBuffer::<Rgb<u16>, Vec<u16>>::from_raw(w, h, dst)
                    .map(DynamicImage::ImageRgb16)
                    .ok_or_else(|| "Failed to construct RGB16 AVIF".to_string())
            }
        }
    }
}

fn convert_yuv8(
    planar: &YuvPlanarImage<u8>,
    dst: &mut [u8],
    dst_stride: u32,
    chroma: ChromaSampling,
    conv: Conversion,
    range: YuvRange,
    has_alpha: bool,
) -> Result<(), String> {
    let res = match (conv, chroma) {
        (Conversion::Gbr, ChromaSampling::Cs444) => {
            if has_alpha {
                yuv::gbr_to_rgba(planar, dst, dst_stride, range)
            } else {
                yuv::gbr_to_rgb(planar, dst, dst_stride, range)
            }
        }
        (Conversion::Gbr, _) => {
            return Err("AVIF identity matrix cannot use chroma subsampling".to_string())
        }
        (Conversion::YCgCo, ChromaSampling::Cs444) => {
            if has_alpha {
                yuv::ycgco444_to_rgba(planar, dst, dst_stride, range)
            } else {
                yuv::ycgco444_to_rgb(planar, dst, dst_stride, range)
            }
        }
        (Conversion::YCgCo, ChromaSampling::Cs422) => {
            if has_alpha {
                yuv::ycgco422_to_rgba(planar, dst, dst_stride, range)
            } else {
                yuv::ycgco422_to_rgb(planar, dst, dst_stride, range)
            }
        }
        (Conversion::YCgCo, ChromaSampling::Cs420) => {
            if has_alpha {
                yuv::ycgco420_to_rgba(planar, dst, dst_stride, range)
            } else {
                yuv::ycgco420_to_rgb(planar, dst, dst_stride, range)
            }
        }
        (Conversion::Matrix(m), ChromaSampling::Cs444) => {
            if has_alpha {
                yuv::yuv444_to_rgba(planar, dst, dst_stride, range, m)
            } else {
                yuv::yuv444_to_rgb(planar, dst, dst_stride, range, m)
            }
        }
        (Conversion::Matrix(m), ChromaSampling::Cs422) => {
            if has_alpha {
                yuv::yuv422_to_rgba(planar, dst, dst_stride, range, m)
            } else {
                yuv::yuv422_to_rgb(planar, dst, dst_stride, range, m)
            }
        }
        (Conversion::Matrix(m), ChromaSampling::Cs420) => {
            if has_alpha {
                yuv::yuv420_to_rgba(planar, dst, dst_stride, range, m)
            } else {
                yuv::yuv420_to_rgb(planar, dst, dst_stride, range, m)
            }
        }
        (_, ChromaSampling::Monochrome) => {
            return Err("Invalid monochrome plane in color YUV conversion".to_string())
        }
    };
    res.map_err(|e| format!("AVIF YUV->RGB8 conversion failed: {e}"))
}

#[allow(clippy::too_many_arguments)]
fn convert_yuv16(
    planar: &YuvPlanarImage<u16>,
    dst: &mut [u16],
    dst_stride: u32,
    chroma: ChromaSampling,
    depth: Depth,
    conv: Conversion,
    range: YuvRange,
    has_alpha: bool,
) -> Result<(), String> {
    let res = match (conv, chroma, depth) {
        (Conversion::Gbr, ChromaSampling::Cs444, Depth::Depth10) => {
            if has_alpha {
                yuv::gb10_to_rgba10(planar, dst, dst_stride, range)
            } else {
                yuv::gb10_to_rgb10(planar, dst, dst_stride, range)
            }
        }
        (Conversion::Gbr, ChromaSampling::Cs444, Depth::Depth12) => {
            if has_alpha {
                yuv::gb12_to_rgba12(planar, dst, dst_stride, range)
            } else {
                yuv::gb12_to_rgb12(planar, dst, dst_stride, range)
            }
        }
        (Conversion::Gbr, ChromaSampling::Cs444, _) => {
            if has_alpha {
                yuv::gb16_to_rgba16(planar, dst, dst_stride, range)
            } else {
                yuv::gb16_to_rgb16(planar, dst, dst_stride, range)
            }
        }
        (Conversion::Gbr, _, _) => {
            return Err("AVIF identity matrix cannot use chroma subsampling".to_string())
        }
        (Conversion::YCgCo, ChromaSampling::Cs444, Depth::Depth10) => {
            if has_alpha {
                yuv::icgc410_to_rgba10(planar, dst, dst_stride, range)
            } else {
                yuv::icgc410_to_rgb10(planar, dst, dst_stride, range)
            }
        }
        (Conversion::YCgCo, ChromaSampling::Cs422, Depth::Depth10) => {
            if has_alpha {
                yuv::icgc210_to_rgba10(planar, dst, dst_stride, range)
            } else {
                yuv::icgc210_to_rgb10(planar, dst, dst_stride, range)
            }
        }
        (Conversion::YCgCo, ChromaSampling::Cs420, Depth::Depth10) => {
            if has_alpha {
                yuv::icgc010_to_rgba10(planar, dst, dst_stride, range)
            } else {
                yuv::icgc010_to_rgb10(planar, dst, dst_stride, range)
            }
        }
        (Conversion::YCgCo, ChromaSampling::Cs444, Depth::Depth12) => {
            if has_alpha {
                yuv::icgc412_to_rgba12(planar, dst, dst_stride, range)
            } else {
                yuv::icgc412_to_rgb12(planar, dst, dst_stride, range)
            }
        }
        (Conversion::YCgCo, ChromaSampling::Cs422, Depth::Depth12) => {
            if has_alpha {
                yuv::icgc212_to_rgba12(planar, dst, dst_stride, range)
            } else {
                yuv::icgc212_to_rgb12(planar, dst, dst_stride, range)
            }
        }
        (Conversion::YCgCo, ChromaSampling::Cs420, Depth::Depth12) => {
            if has_alpha {
                yuv::icgc012_to_rgba12(planar, dst, dst_stride, range)
            } else {
                yuv::icgc012_to_rgb12(planar, dst, dst_stride, range)
            }
        }
        (Conversion::YCgCo, _, _) => return Err("Unsupported AVIF YCgCo bit depth".to_string()),
        (Conversion::Matrix(m), ChromaSampling::Cs444, Depth::Depth10) => {
            if has_alpha {
                yuv::i410_to_rgba10(planar, dst, dst_stride, range, m)
            } else {
                yuv::i410_to_rgb10(planar, dst, dst_stride, range, m)
            }
        }
        (Conversion::Matrix(m), ChromaSampling::Cs444, Depth::Depth12) => {
            if has_alpha {
                yuv::i412_to_rgba12(planar, dst, dst_stride, range, m)
            } else {
                yuv::i412_to_rgb12(planar, dst, dst_stride, range, m)
            }
        }
        (Conversion::Matrix(m), ChromaSampling::Cs444, _) => {
            if has_alpha {
                yuv::i416_to_rgba16(planar, dst, dst_stride, range, m)
            } else {
                yuv::i416_to_rgb16(planar, dst, dst_stride, range, m)
            }
        }
        (Conversion::Matrix(m), ChromaSampling::Cs422, Depth::Depth10) => {
            if has_alpha {
                yuv::i210_to_rgba10(planar, dst, dst_stride, range, m)
            } else {
                yuv::i210_to_rgb10(planar, dst, dst_stride, range, m)
            }
        }
        (Conversion::Matrix(m), ChromaSampling::Cs422, Depth::Depth12) => {
            if has_alpha {
                yuv::i212_to_rgba12(planar, dst, dst_stride, range, m)
            } else {
                yuv::i212_to_rgb12(planar, dst, dst_stride, range, m)
            }
        }
        (Conversion::Matrix(m), ChromaSampling::Cs422, _) => {
            if has_alpha {
                yuv::i216_to_rgba16(planar, dst, dst_stride, range, m)
            } else {
                yuv::i216_to_rgb16(planar, dst, dst_stride, range, m)
            }
        }
        (Conversion::Matrix(m), ChromaSampling::Cs420, Depth::Depth10) => {
            if has_alpha {
                yuv::i010_to_rgba10(planar, dst, dst_stride, range, m)
            } else {
                yuv::i010_to_rgb10(planar, dst, dst_stride, range, m)
            }
        }
        (Conversion::Matrix(m), ChromaSampling::Cs420, Depth::Depth12) => {
            if has_alpha {
                yuv::i012_to_rgba12(planar, dst, dst_stride, range, m)
            } else {
                yuv::i012_to_rgb12(planar, dst, dst_stride, range, m)
            }
        }
        (Conversion::Matrix(m), ChromaSampling::Cs420, _) => {
            if has_alpha {
                yuv::i016_to_rgba16(planar, dst, dst_stride, range, m)
            } else {
                yuv::i016_to_rgb16(planar, dst, dst_stride, range, m)
            }
        }
        (Conversion::Matrix(_), ChromaSampling::Monochrome, _) => {
            return Err("Invalid monochrome plane in color YUV conversion".to_string())
        }
    };
    res.map_err(|e| format!("AVIF YUV->RGB16 conversion failed: {e}"))?;

    if depth != Depth::Depth16 {
        let shift = 16 - depth.bits();
        let low_shift = depth.bits() - shift;
        for sample in dst.iter_mut() {
            *sample = (*sample << shift) | (*sample >> low_shift);
        }
    }
    Ok(())
}

fn apply_alpha_frame(
    img: &mut DynamicImage,
    alpha: &FrameTempRef<'_>,
    premultiplied: bool,
) -> Result<(), String> {
    let depth = alpha.depth()?;
    let range = alpha.range();
    let (aw, ah) = alpha.dimensions()?;
    if aw != img.width() || ah != img.height() {
        return Err(format!(
            "AVIF alpha dimensions {}x{} do not match color {}x{}",
            aw,
            ah,
            img.width(),
            img.height()
        ));
    }

    match (img, depth) {
        (DynamicImage::ImageRgba8(rgba), Depth::Depth8) => {
            let y = unsafe { alpha.plane_u8(0)? };
            for (row_idx, row) in rgba.rows_mut().enumerate() {
                let y_row = &y.buf[row_idx * y.stride..row_idx * y.stride + y.width];
                for (px, &ay) in row.zip(y_row.iter()) {
                    let a = luma8(ay, range);
                    px[3] = a;
                    if premultiplied && a != 0 && a != 255 {
                        px[0] = ((u16::from(px[0]) * 255) / u16::from(a)).min(255) as u8;
                        px[1] = ((u16::from(px[1]) * 255) / u16::from(a)).min(255) as u8;
                        px[2] = ((u16::from(px[2]) * 255) / u16::from(a)).min(255) as u8;
                    }
                }
            }
        }
        (DynamicImage::ImageRgba8(rgba), depth) => {
            let y = unsafe { alpha.plane_u16_bytes(0)? };
            for (row_idx, row) in rgba.rows_mut().enumerate() {
                let y_row = &y.buf[row_idx * y.stride..row_idx * y.stride + y.width];
                for (px, &ay_pair) in row.zip(y_row.iter()) {
                    let a = (luma16(u16::from_ne_bytes(ay_pair), depth, range) >> 8) as u8;
                    px[3] = a;
                    if premultiplied && a != 0 && a != 255 {
                        px[0] = ((u16::from(px[0]) * 255) / u16::from(a)).min(255) as u8;
                        px[1] = ((u16::from(px[1]) * 255) / u16::from(a)).min(255) as u8;
                        px[2] = ((u16::from(px[2]) * 255) / u16::from(a)).min(255) as u8;
                    }
                }
            }
        }
        (DynamicImage::ImageRgba16(rgba16), Depth::Depth8) => {
            let y = unsafe { alpha.plane_u8(0)? };
            for (row_idx, row) in rgba16.rows_mut().enumerate() {
                let y_row = &y.buf[row_idx * y.stride..row_idx * y.stride + y.width];
                for (px, &ay) in row.zip(y_row.iter()) {
                    let a = luma16(u16::from(ay), Depth::Depth8, range);
                    px[3] = a;
                    if premultiplied && a != 0 && a != u16::MAX {
                        px[0] = ((u32::from(px[0]) * 0xFFFF) / u32::from(a)).min(0xFFFF) as u16;
                        px[1] = ((u32::from(px[1]) * 0xFFFF) / u32::from(a)).min(0xFFFF) as u16;
                        px[2] = ((u32::from(px[2]) * 0xFFFF) / u32::from(a)).min(0xFFFF) as u16;
                    }
                }
            }
        }
        (DynamicImage::ImageRgba16(rgba16), depth) => {
            let y = unsafe { alpha.plane_u16_bytes(0)? };
            for (row_idx, row) in rgba16.rows_mut().enumerate() {
                let y_row = &y.buf[row_idx * y.stride..row_idx * y.stride + y.width];
                for (px, &ay_pair) in row.zip(y_row.iter()) {
                    let a = luma16(u16::from_ne_bytes(ay_pair), depth, range);
                    px[3] = a;
                    if premultiplied && a != 0 && a != u16::MAX {
                        px[0] = ((u32::from(px[0]) * 0xFFFF) / u32::from(a)).min(0xFFFF) as u16;
                        px[1] = ((u32::from(px[1]) * 0xFFFF) / u32::from(a)).min(0xFFFF) as u16;
                        px[2] = ((u32::from(px[2]) * 0xFFFF) / u32::from(a)).min(0xFFFF) as u16;
                    }
                }
            }
        }
        _ => return Err("Unexpected target buffer format for AVIF alpha".to_string()),
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rgb::FromSlice;

    #[test]
    fn avif_roundtrip_opaque_and_alpha() {
        let mut rgba = Vec::with_capacity(24 * 18 * 4);
        for y in 0..18 {
            for x in 0..24 {
                rgba.extend_from_slice(&[
                    (x * 10) as u8,
                    (y * 12) as u8,
                    180,
                    if x < 12 { 100 } else { 255 },
                ]);
            }
        }
        let img = ravif::Img::new(rgba.as_rgba(), 24, 18);
        let encoded = ravif::Encoder::new()
            .with_quality(80.0)
            .with_speed(8)
            .with_num_threads(Some(1))
            .encode_rgba(img)
            .expect("encode avif rgba");

        assert!(is_avif_bytes(&encoded.avif_file));
        let dims = probe_avif_dimensions(&encoded.avif_file).expect("probe avif dims");
        assert_eq!(dims, (24, 18));

        let decoded = decode_avif_bytes(&encoded.avif_file).expect("decode avif rgba");
        assert_eq!(decoded.width(), 24);
        assert_eq!(decoded.height(), 18);
        assert!(matches!(
            decoded,
            DynamicImage::ImageRgba8(_) | DynamicImage::ImageRgba16(_)
        ));

        let mut rgb = Vec::with_capacity(24 * 18 * 3);
        for y in 0..18 {
            for x in 0..24 {
                rgb.extend_from_slice(&[(x * 10) as u8, (y * 12) as u8, 120]);
            }
        }
        let rgb_img = ravif::Img::new(rgb.as_rgb(), 24, 18);
        let encoded_rgb = ravif::Encoder::new()
            .with_quality(80.0)
            .with_speed(8)
            .with_num_threads(Some(1))
            .encode_rgb(rgb_img)
            .expect("encode avif rgb");
        let decoded_rgb = decode_avif_bytes(&encoded_rgb.avif_file).expect("decode avif rgb");
        assert_eq!(decoded_rgb.width(), 24);
        assert_eq!(decoded_rgb.height(), 18);
    }

    #[test]
    fn rejects_invalid_avif_bytes() {
        assert!(!is_avif_bytes(b"\x89PNG\r\n\x1a\n"));
        assert!(decode_avif_bytes(b"not an avif file").is_err());
    }
}
