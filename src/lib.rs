//! Zero-dependency binary image header parser and portrait crop framing validator.
//!
//! Maintained by the [Face Lookup](https://facelookup.net/) team to document
//! offline pre-upload checks for authorized portrait searches. This crate
//! inspects file headers and crop geometry only; it does not verify identity or
//! make network requests.
//!
//! # Quick Example
//!
//! ```
//! use portrait_image_check::{evaluate_framing, FaceBox, FramingConfig, Readiness};
//!
//! let face = FaceBox { x: 280, y: 220, width: 340, height: 380 };
//! let report = evaluate_framing(900, 1100, Some(face), FramingConfig::default()).unwrap();
//! assert_eq!(report.readiness, Readiness::Ready);
//! assert_eq!(report.recommended_crop.unwrap().width, 578);
//! ```

#![forbid(unsafe_code)]

use std::fmt;

/// Image formats recognized by [`parse_header`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    WebP,
    Gif,
}

/// Dimensions and format parsed from an image header without decoding full pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImageHeader {
    pub format: ImageFormat,
    pub width: u32,
    pub height: u32,
}

/// Axis-aligned pixel rectangle inside an image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FaceBox {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Overall technical readiness level for a portrait input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Readiness {
    Ready,
    Warning,
    Reject,
}

/// Configurable thresholds used by [`evaluate_framing`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FramingConfig {
    pub min_image_edge_px: u32,
    pub min_face_edge_px: u32,
    pub min_margin_ratio: f64,
    pub max_face_area_ratio: f64,
    pub crop_padding_ratio: f64,
}

impl Default for FramingConfig {
    fn default() -> Self {
        Self {
            min_image_edge_px: 320,
            min_face_edge_px: 96,
            min_margin_ratio: 0.08,
            max_face_area_ratio: 0.85,
            crop_padding_ratio: 0.35,
        }
    }
}

/// Structured framing evaluation outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FramingReport {
    pub readiness: Readiness,
    pub reasons: Vec<String>,
    pub recommended_crop: Option<FaceBox>,
}

/// Error returned for malformed image headers or invalid geometry inputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckError {
    EmptyInput,
    UnsupportedFormat,
    TruncatedHeader(&'static str),
    InvalidDimensions(&'static str),
    FaceOutOfBounds,
    InvalidPadding,
}

impl fmt::Display for CheckError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyInput => write!(f, "input byte slice is empty"),
            Self::UnsupportedFormat => write!(f, "unsupported or unrecognized image signature"),
            Self::TruncatedHeader(fmt_name) => write!(f, "truncated {fmt_name} header"),
            Self::InvalidDimensions(msg) => write!(f, "invalid dimensions: {msg}"),
            Self::FaceOutOfBounds => write!(f, "face box exceeds image bounds"),
            Self::InvalidPadding => write!(f, "padding ratio must be finite and within 0.0..=2.0"),
        }
    }
}

impl std::error::Error for CheckError {}

/// Parses image format and dimensions from the leading bytes of a PNG, JPEG, WebP, or GIF file.
pub fn parse_header(bytes: &[u8]) -> Result<ImageHeader, CheckError> {
    if bytes.is_empty() {
        return Err(CheckError::EmptyInput);
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return parse_png(bytes);
    }
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        return parse_jpeg(bytes);
    }
    if bytes.len() >= 4 && &bytes[0..4] == b"RIFF" {
        return parse_webp(bytes);
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return parse_gif(bytes);
    }
    Err(CheckError::UnsupportedFormat)
}

fn parse_png(bytes: &[u8]) -> Result<ImageHeader, CheckError> {
    if bytes.len() < 24 || &bytes[12..16] != b"IHDR" {
        return Err(CheckError::TruncatedHeader("PNG"));
    }
    let width = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let height = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if width == 0 || height == 0 {
        return Err(CheckError::InvalidDimensions("PNG width and height must be > 0"));
    }
    Ok(ImageHeader { format: ImageFormat::Png, width, height })
}

fn parse_gif(bytes: &[u8]) -> Result<ImageHeader, CheckError> {
    if bytes.len() < 10 {
        return Err(CheckError::TruncatedHeader("GIF"));
    }
    let width = u32::from(u16::from_le_bytes([bytes[6], bytes[7]]));
    let height = u32::from(u16::from_le_bytes([bytes[8], bytes[9]]));
    if width == 0 || height == 0 {
        return Err(CheckError::InvalidDimensions("GIF width and height must be > 0"));
    }
    Ok(ImageHeader { format: ImageFormat::Gif, width, height })
}

fn parse_webp(bytes: &[u8]) -> Result<ImageHeader, CheckError> {
    if bytes.len() < 16 || &bytes[8..12] != b"WEBP" {
        return Err(CheckError::TruncatedHeader("WebP"));
    }
    match &bytes[12..16] {
        b"VP8X" => {
            if bytes.len() < 30 {
                return Err(CheckError::TruncatedHeader("WebP VP8X"));
            }
            let w_minus_1 = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], 0]);
            let h_minus_1 = u32::from_le_bytes([bytes[27], bytes[28], bytes[29], 0]);
            Ok(ImageHeader { format: ImageFormat::WebP, width: w_minus_1 + 1, height: h_minus_1 + 1 })
        }
        b"VP8 " => {
            if bytes.len() < 30 || bytes[23] != 0x9D || bytes[24] != 0x01 || bytes[25] != 0x2A {
                return Err(CheckError::TruncatedHeader("WebP VP8"));
            }
            let width = u32::from(u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3FFF);
            let height = u32::from(u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3FFF);
            if width == 0 || height == 0 {
                return Err(CheckError::InvalidDimensions("WebP VP8 dimensions must be > 0"));
            }
            Ok(ImageHeader { format: ImageFormat::WebP, width, height })
        }
        b"VP8L" => {
            if bytes.len() < 25 || bytes[20] != 0x2F {
                return Err(CheckError::TruncatedHeader("WebP VP8L"));
            }
            let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
            let width = (bits & 0x3FFF) + 1;
            let height = ((bits >> 14) & 0x3FFF) + 1;
            Ok(ImageHeader { format: ImageFormat::WebP, width, height })
        }
        _ => Err(CheckError::TruncatedHeader("WebP")),
    }
}

fn parse_jpeg(bytes: &[u8]) -> Result<ImageHeader, CheckError> {
    let mut i = 2usize;
    while i + 1 < bytes.len() {
        if bytes[i] != 0xFF {
            return Err(CheckError::TruncatedHeader("JPEG"));
        }
        while i < bytes.len() && bytes[i] == 0xFF {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let marker = bytes[i];
        i += 1;
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if (0xD0..=0xD8).contains(&marker) || marker == 0x01 {
            continue;
        }
        if i + 2 > bytes.len() {
            return Err(CheckError::TruncatedHeader("JPEG"));
        }
        let seg_len = usize::from(u16::from_be_bytes([bytes[i], bytes[i + 1]]));
        if seg_len < 2 || i + seg_len > bytes.len() {
            return Err(CheckError::TruncatedHeader("JPEG"));
        }
        let is_sof = matches!(
            marker,
            0xC0 | 0xC1 | 0xC2 | 0xC3 | 0xC5 | 0xC6 | 0xC7 | 0xC9 | 0xCA | 0xCB | 0xCD | 0xCE | 0xCF
        );
        if is_sof {
            if seg_len < 7 {
                return Err(CheckError::TruncatedHeader("JPEG SOF"));
            }
            let height = u32::from(u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]));
            let width = u32::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
            if width == 0 || height == 0 {
                return Err(CheckError::InvalidDimensions("JPEG dimensions must be > 0"));
            }
            return Ok(ImageHeader { format: ImageFormat::Jpeg, width, height });
        }
        i += seg_len;
    }
    Err(CheckError::TruncatedHeader("JPEG"))
}

/// Expands `face` by `padding_ratio` on all sides and clamps the result to `(img_width, img_height)`.
pub fn padded_crop(
    img_width: u32,
    img_height: u32,
    face: FaceBox,
    padding_ratio: f64,
) -> Result<FaceBox, CheckError> {
    if img_width == 0 || img_height == 0 {
        return Err(CheckError::InvalidDimensions("image width and height must be > 0"));
    }
    validate_face_box(img_width, img_height, face)?;
    if !padding_ratio.is_finite() || !(0.0..=2.0).contains(&padding_ratio) {
        return Err(CheckError::InvalidPadding);
    }

    let pad_x = (f64::from(face.width) * padding_ratio).round() as u32;
    let pad_y = (f64::from(face.height) * padding_ratio).round() as u32;

    let x0 = face.x.saturating_sub(pad_x);
    let y0 = face.y.saturating_sub(pad_y);
    let x1 = face.x.saturating_add(face.width).saturating_add(pad_x).min(img_width);
    let y1 = face.y.saturating_add(face.height).saturating_add(pad_y).min(img_height);

    Ok(FaceBox {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    })
}

/// Evaluates image dimensions and optional face-box framing against `cfg`.
pub fn evaluate_framing(
    img_width: u32,
    img_height: u32,
    face: Option<FaceBox>,
    cfg: FramingConfig,
) -> Result<FramingReport, CheckError> {
    if img_width == 0 || img_height == 0 || cfg.min_image_edge_px == 0 || cfg.min_face_edge_px == 0 {
        return Err(CheckError::InvalidDimensions("dimensions and thresholds must be > 0"));
    }
    if !cfg.crop_padding_ratio.is_finite() || !(0.0..=2.0).contains(&cfg.crop_padding_ratio) {
        return Err(CheckError::InvalidPadding);
    }

    let mut readiness = Readiness::Ready;
    let mut reasons = Vec::new();

    if img_width.min(img_height) < cfg.min_image_edge_px {
        readiness = Readiness::Reject;
        reasons.push(format!(
            "shortest image edge {}px is below minimum {}px",
            img_width.min(img_height),
            cfg.min_image_edge_px
        ));
    }

    let mut recommended_crop = None;
    if let Some(f) = face {
        validate_face_box(img_width, img_height, f)?;

        if f.width.min(f.height) < cfg.min_face_edge_px {
            readiness = Readiness::Reject;
            reasons.push(format!(
                "face box {}x{}px is below minimum {}px",
                f.width, f.height, cfg.min_face_edge_px
            ));
        }

        let left = f64::from(f.x) / f64::from(f.width);
        let top = f64::from(f.y) / f64::from(f.height);
        let right = f64::from(img_width - (f.x + f.width)) / f64::from(f.width);
        let bottom = f64::from(img_height - (f.y + f.height)) / f64::from(f.height);
        let min_margin = left.min(right).min(top.min(bottom));
        let area_ratio =
            (f64::from(f.width) * f64::from(f.height)) / (f64::from(img_width) * f64::from(img_height));

        if min_margin < cfg.min_margin_ratio || area_ratio > cfg.max_face_area_ratio {
            if readiness == Readiness::Ready {
                readiness = Readiness::Warning;
            }
            reasons.push("face crop sits close to image edge; keep extra margin".to_string());
        }

        recommended_crop = Some(padded_crop(img_width, img_height, f, cfg.crop_padding_ratio)?);
    }

    Ok(FramingReport { readiness, reasons, recommended_crop })
}

fn validate_face_box(img_width: u32, img_height: u32, face: FaceBox) -> Result<(), CheckError> {
    if face.width == 0 || face.height == 0 {
        return Err(CheckError::InvalidDimensions("face box width and height must be > 0"));
    }
    let end_x = face.x.checked_add(face.width).ok_or(CheckError::FaceOutOfBounds)?;
    let end_y = face.y.checked_add(face.height).ok_or(CheckError::FaceOutOfBounds)?;
    if end_x > img_width || end_y > img_height {
        return Err(CheckError::FaceOutOfBounds);
    }
    Ok(())
}
