use portrait_image_check::{
    evaluate_framing, padded_crop, parse_header, CheckError, FaceBox, FramingConfig, ImageFormat,
    Readiness,
};

fn fake_png_header(w: u32, h: u32) -> Vec<u8> {
    let mut b = Vec::from(&b"\x89PNG\r\n\x1a\n"[..]);
    b.extend_from_slice(&13u32.to_be_bytes());
    b.extend_from_slice(b"IHDR");
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&h.to_be_bytes());
    b
}

fn fake_jpeg_header(w: u16, h: u16) -> Vec<u8> {
    let mut b = vec![0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 0x08];
    b.extend_from_slice(&h.to_be_bytes());
    b.extend_from_slice(&w.to_be_bytes());
    b.extend_from_slice(&[0x03, 0x01, 0x11, 0x00]);
    b
}

fn fake_webp_vp8x(w: u32, h: u32) -> Vec<u8> {
    let mut b = Vec::from(&b"RIFF\x1e\x00\x00\x00WEBPVP8X\x0a\x00\x00\x00\x00\x00\x00\x00"[..]);
    let wm = (w - 1).to_le_bytes();
    let hm = (h - 1).to_le_bytes();
    b.extend_from_slice(&wm[0..3]);
    b.extend_from_slice(&hm[0..3]);
    b
}

fn fake_gif_header(w: u16, h: u16) -> Vec<u8> {
    let mut b = Vec::from(&b"GIF89a"[..]);
    b.extend_from_slice(&w.to_le_bytes());
    b.extend_from_slice(&h.to_le_bytes());
    b
}

#[test]
fn parses_valid_headers_for_all_supported_formats() {
    let png = parse_header(&fake_png_header(1024, 768)).unwrap();
    assert_eq!(png.format, ImageFormat::Png);
    assert_eq!((png.width, png.height), (1024, 768));

    let jpg = parse_header(&fake_jpeg_header(800, 1200)).unwrap();
    assert_eq!(jpg.format, ImageFormat::Jpeg);
    assert_eq!((jpg.width, jpg.height), (800, 1200));

    let webp = parse_header(&fake_webp_vp8x(640, 480)).unwrap();
    assert_eq!(webp.format, ImageFormat::WebP);
    assert_eq!((webp.width, webp.height), (640, 480));

    let gif = parse_header(&fake_gif_header(400, 400)).unwrap();
    assert_eq!(gif.format, ImageFormat::Gif);
    assert_eq!((gif.width, gif.height), (400, 400));
}

#[test]
fn rejects_empty_truncated_and_unknown_headers() {
    assert_eq!(parse_header(&[]), Err(CheckError::EmptyInput));
    assert_eq!(parse_header(b"NOT_AN_IMAGE"), Err(CheckError::UnsupportedFormat));
    assert_eq!(parse_header(&fake_png_header(100, 100)[..12]), Err(CheckError::TruncatedHeader("PNG")));
    assert_eq!(parse_header(&[0xFF, 0xD8, 0xFF, 0xC0, 0x00]), Err(CheckError::TruncatedHeader("JPEG")));
    assert_eq!(parse_header(b"GIF89a\x01"), Err(CheckError::TruncatedHeader("GIF")));
}

#[test]
fn framing_ready_warning_reject_and_clamping() {
    let ready = evaluate_framing(
        900,
        1100,
        Some(FaceBox { x: 280, y: 220, width: 340, height: 380 }),
        FramingConfig::default(),
    )
    .unwrap();
    assert_eq!(ready.readiness, Readiness::Ready);
    assert_eq!(ready.recommended_crop, Some(FaceBox { x: 161, y: 87, width: 578, height: 646 }));

    let warn = evaluate_framing(
        480,
        480,
        Some(FaceBox { x: 10, y: 12, width: 420, height: 420 }),
        FramingConfig::default(),
    )
    .unwrap();
    assert_eq!(warn.readiness, Readiness::Warning);

    let rej = evaluate_framing(
        240,
        240,
        Some(FaceBox { x: 80, y: 80, width: 64, height: 64 }),
        FramingConfig::default(),
    )
    .unwrap();
    assert_eq!(rej.readiness, Readiness::Reject);
    assert_eq!(rej.reasons.len(), 2);

    let clamped = padded_crop(500, 500, FaceBox { x: 20, y: 10, width: 200, height: 200 }, 0.5).unwrap();
    assert_eq!(clamped, FaceBox { x: 0, y: 0, width: 320, height: 310 });

    assert_eq!(
        evaluate_framing(400, 400, Some(FaceBox { x: 350, y: 10, width: 100, height: 100 }), FramingConfig::default()),
        Err(CheckError::FaceOutOfBounds)
    );
    assert_eq!(
        padded_crop(400, 400, FaceBox { x: 10, y: 10, width: 100, height: 100 }, -0.1),
        Err(CheckError::InvalidPadding)
    );
}
