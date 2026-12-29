# portrait-image-check

Zero-dependency, `#![forbid(unsafe_code)]` Rust library for inspecting binary image headers (PNG, JPEG, WebP, GIF) and validating portrait crop framing before running visual or reverse face searches.

Maintained by the [Face Lookup](https://facelookup.net/) team to share our offline pre-upload header and crop geometry checks for authorized portrait searches. All checks inspect technical file structure and framing geometry only; they do not verify identity or contact external services.

## Features

- **Pure-Rust header sniffing (`parse_header`)**: Extracts width, height, and format from PNG (`IHDR`), JPEG (`SOF0`/`SOF2`), WebP (`VP8`/`VP8L`/`VP8X`), and GIF (`GIF87a`/`GIF89a`) byte slices without decoding full pixel buffers.
- **Strict error reporting**: Rejects empty, truncated, corrupt, or unsupported byte buffers with typed `CheckError` values.
- **Portrait framing & padded crop calculation (`evaluate_framing`, `padded_crop`)**: Validates minimum image dimensions, face box bounds, edge margins, and computes a clamped padded crop box.

## Usage

Add to `Cargo.toml`:

```toml
[dependencies]
portrait-image-check = "0.1"
```

Example:

```rust
use portrait_image_check::{evaluate_framing, FaceBox, FramingConfig, Readiness};

let face = FaceBox { x: 280, y: 220, width: 340, height: 380 };
let report = evaluate_framing(900, 1100, Some(face), FramingConfig::default()).unwrap();

assert_eq!(report.readiness, Readiness::Ready);
let crop = report.recommended_crop.unwrap();
println!("{}x{} at ({}, {})", crop.width, crop.height, crop.x, crop.y);
// Output: 578x646 at (161, 87)
```

## Running Tests

```sh
cargo test
```

## License

MIT — see [LICENSE](LICENSE).
