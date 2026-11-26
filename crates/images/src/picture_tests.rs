#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::*;
use image::RgbaImage;

fn rgba(w: u32, h: u32) -> RgbaImage {
    RgbaImage::from_fn(w, h, |x, y| Rgba([(x * 13) as u8, (y * 29) as u8, (x * y) as u8, (255 - x) as u8]))
}

#[test]
fn png_round_trips_every_colour_type() {
    let base = DynamicImage::ImageRgba8(rgba(37, 21));
    for img in [
        DynamicImage::ImageLuma8(base.to_luma8()),
        DynamicImage::ImageLumaA8(base.to_luma_alpha8()),
        DynamicImage::ImageRgb8(base.to_rgb8()),
        base.clone(),
        DynamicImage::ImageLuma16(base.to_luma16()),
        DynamicImage::ImageLumaA16(base.to_luma_alpha16()),
        DynamicImage::ImageRgb16(base.to_rgb16()),
        DynamicImage::ImageRgba16(base.to_rgba16()),
    ] {
        let png = encode_png(&img).unwrap();
        assert_eq!(dimensions(&png), Some((37, 21)));
        assert_eq!(color_type(&png), Some(img.color()));
        let back = load(&png).unwrap();
        assert_eq!(back, img, "{:?}", img.color());
    }
}

/// The PNG decoder gives what `image`'s own decoder (png 0.18) gave: same variant, same pixels.
#[test]
fn png_decodes_like_image() {
    let base = DynamicImage::ImageRgba8(rgba(19, 7));
    for img in [DynamicImage::ImageLuma8(base.to_luma8()), DynamicImage::ImageRgb16(base.to_rgb16()), base.clone()] {
        let mut theirs = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut theirs), ImageFormat::Png).unwrap();
        assert_eq!(load(&theirs).unwrap(), image::load_from_memory(&theirs).unwrap());
        // And image reads ours back the same.
        let ours = encode_png(&img).unwrap();
        assert_eq!(image::load_from_memory(&ours).unwrap(), img);
    }
}

#[test]
fn png_limits_are_honoured() {
    let png = encode_png_rgba8(40, 30, rgba(40, 30).as_raw()).unwrap();
    let mut limits = Limits::default();
    limits.max_image_width = Some(39);
    assert!(decode(&png, &limits).is_err());
    let mut limits = Limits::default();
    limits.max_alloc = Some(40 * 30 * 4 - 1);
    assert!(decode(&png, &limits).is_err());
    assert!(decode(&png, &Limits::default()).is_ok());
}

#[test]
fn png_icc_profile_is_read() {
    let mut png = Vec::new();
    {
        let mut info = rusty_png::Info::with_size(2, 1);
        info.color_type = rusty_png::ColorType::Rgb;
        info.bit_depth = rusty_png::BitDepth::Eight;
        info.icc_profile = Some(b"not really a profile".to_vec().into());
        let enc = rusty_png::Encoder::with_info(&mut png, info).unwrap();
        enc.write_header().unwrap().write_image_data(&[1, 2, 3, 4, 5, 6]).unwrap();
    }
    assert_eq!(icc_profile(&png).as_deref(), Some(&b"not really a profile"[..]));
    assert_eq!(icc_profile(&encode_png_rgba8(1, 1, &[0; 4]).unwrap()), None);
}

#[test]
fn a_png_damaged_before_its_pixels_has_no_size() {
    // A 2×1 palette PNG; then its PLTE chunk is damaged (CRC mismatch). `image` read every chunk
    // before the pixel data to report a size, so such a file had none; it still has none.
    let mut png = Vec::new();
    {
        let mut enc = rusty_png::Encoder::new(&mut png, 2, 1);
        enc.set_color(rusty_png::ColorType::Indexed);
        enc.set_depth(rusty_png::BitDepth::Eight);
        enc.set_palette(vec![255, 0, 0, 0, 0, 255]);
        enc.write_header().unwrap().write_image_data(&[0, 1]).unwrap();
    }
    assert_eq!(dimensions(&png), Some((2, 1)));
    assert_eq!(color_type(&png), Some(ColorType::Rgb8));
    assert_eq!(load(&png).unwrap().to_rgba8().get_pixel(1, 0).0, [0, 0, 255, 255]);
    let plte = png.windows(4).position(|w| w == b"PLTE").unwrap();
    png[plte + 4] ^= 0x40;
    assert_eq!(dimensions(&png), None);
    assert!(load(&png).is_err());
}

#[test]
fn wrong_sizes_and_float_pictures_are_errors_not_panics() {
    assert!(encode_png_rgba8(4, 4, &[0; 15]).is_err());
    assert!(encode_png(&DynamicImage::ImageRgb32F(image::Rgb32FImage::new(2, 2))).is_err());
    assert!(encode_gif_rgba8(2, 2, &[0; 15]).is_err());
    assert!(encode_webp(2, 2, ExtendedColorType::Rgb8, &[0; 11]).is_err());
    assert!(load(b"\x89PNG\r\n\x1a\n garbage").is_err());
    assert!(load(b"GIF89a garbage").is_err());
    assert!(load(b"RIFF\0\0\0\0WEBPVP8 garbage").is_err());
    assert_eq!(dimensions(b"not a picture"), None);
    assert_eq!(color_type(b"GIF89a"), None);
    assert_eq!(icc_profile(b"RIFF\0\0\0\0WEBP"), None);
}

/// A 4×3 GIF: frame 1 is 2×2 at (1, 1), palette red/green with index 1 transparent; frame 2
/// covers the canvas in blue.
fn two_frame_gif() -> Vec<u8> {
    let mut gif = Vec::new();
    {
        let mut enc = rusty_gif::Encoder::new(&mut gif, 4, 3, &[]).unwrap();
        let frame = rusty_gif::Frame {
            left: 1,
            top: 1,
            width: 2,
            height: 2,
            buffer: std::borrow::Cow::Borrowed(&[0, 1, 1, 0]),
            palette: Some(vec![255, 0, 0, 0, 255, 0]),
            transparent: Some(1),
            ..rusty_gif::Frame::default()
        };
        enc.write_frame(&frame).unwrap();
        let frame = rusty_gif::Frame {
            width: 4,
            height: 3,
            buffer: std::borrow::Cow::Owned(vec![0u8; 12]),
            palette: Some(vec![0, 0, 255]),
            ..rusty_gif::Frame::default()
        };
        enc.write_frame(&frame).unwrap();
    }
    gif
}

/// A GIF is its first frame placed on the canvas, as `image` decoded it: transparent black
/// around it, and transparent pixels keeping their palette colour with alpha 0.
#[test]
fn gif_first_frame_lands_on_its_canvas() {
    let gif = two_frame_gif();
    assert_eq!(dimensions(&gif), Some((4, 3)));
    assert_eq!(color_type(&gif), Some(ColorType::Rgba8));
    let img = load(&gif).unwrap().into_rgba8();
    assert_eq!(img.dimensions(), (4, 3));
    assert_eq!(img.get_pixel(0, 0).0, [0, 0, 0, 0]);
    assert_eq!(img.get_pixel(1, 1).0, [255, 0, 0, 255]);
    assert_eq!(img.get_pixel(2, 1).0, [0, 255, 0, 0]);
    assert_eq!(img.get_pixel(2, 2).0, [255, 0, 0, 255]);
}

#[test]
fn gif_and_webp_round_trip() {
    let px = rgba(9, 5);
    let opaque = DynamicImage::ImageRgba8(px.clone()).to_rgb8();
    // Few colours: the GIF palette holds them exactly.
    let few = RgbaImage::from_fn(9, 5, |x, _| if x % 2 == 0 { Rgba([255, 0, 0, 255]) } else { Rgba([0, 0, 255, 255]) });
    let gif = encode_gif_rgba8(9, 5, few.as_raw()).unwrap();
    assert_eq!(load(&gif).unwrap().into_rgba8(), few);
    let webp = encode_webp(9, 5, ExtendedColorType::Rgba8, px.as_raw()).unwrap();
    assert_eq!(dimensions(&webp), Some((9, 5)));
    assert_eq!(color_type(&webp), Some(ColorType::Rgba8));
    assert_eq!(load(&webp).unwrap(), DynamicImage::ImageRgba8(px));
    let webp = encode_webp(9, 5, ExtendedColorType::Rgb8, opaque.as_raw()).unwrap();
    assert_eq!(color_type(&webp), Some(ColorType::Rgb8));
    assert_eq!(load(&webp).unwrap(), DynamicImage::ImageRgb8(opaque));
}

#[test]
fn jpeg_round_trips_and_a_missing_end_marker_still_opens() {
    use image::ImageEncoder;
    let rgb = image::RgbImage::from_fn(40, 24, |x, y| Rgb([(x * 6) as u8, (y * 10) as u8, 128]));
    let jpeg = encode_jpeg_rgb8(40, 24, rgb.as_raw(), 92).unwrap();
    assert_eq!(dimensions(&jpeg), Some((40, 24)));
    assert_eq!(color_type(&jpeg), Some(ColorType::Rgb8));
    // JFIF density as image wrote it: units 0 (aspect ratio), 1:1.
    let app0 = jpeg.windows(5).position(|w| w == b"JFIF\0").unwrap();
    assert_eq!(&jpeg[app0 + 7..app0 + 12], &[0, 0, 1, 0, 1]);
    let back = load(&jpeg).unwrap();
    assert_eq!((back.color(), back.width(), back.height()), (ColorType::Rgb8, 40, 24));
    let worst = back.as_bytes().iter().zip(rgb.as_raw()).map(|(&a, &b)| a.abs_diff(b)).max().unwrap();
    assert!(worst <= 12, "{worst}");
    // Without its end-of-image marker it decodes the same.
    let cut = &jpeg[..jpeg.len() - 2];
    assert_eq!(load(cut).unwrap(), back);
    // Grey stays grey.
    let grey = image::GrayImage::from_fn(16, 8, |x, _| Luma([(x * 16) as u8]));
    let mut g = Vec::new();
    image::codecs::jpeg::JpegEncoder::new(&mut g).write_image(grey.as_raw(), 16, 8, ExtendedColorType::L8).unwrap();
    assert_eq!(color_type(&g), Some(ColorType::L8));
    assert_eq!(load(&g).unwrap().color(), ColorType::L8);
}

#[test]
fn jpeg_limits_and_bad_input_are_errors() {
    let jpeg = encode_jpeg_rgb8(40, 24, &[90; 40 * 24 * 3], 80).unwrap();
    let mut limits = Limits::default();
    limits.max_image_width = Some(39);
    assert!(decode(&jpeg, &limits).is_err());
    assert!(encode_jpeg_rgb8(70_000, 1, &[0; 210_000], 80).is_err());
    assert!(encode_jpeg_rgb8(4, 4, &[0; 47], 80).is_err());
    assert!(load(b"\xFF\xD8\xFF\xD9").is_err());
}

/// rusty_jpeg 0.4.7 refused entropy-coded data with a bad Huffman code, which zune-jpeg (`image`)
/// conceals: such a file still opens, through `image`, as it did before, though rusty_jpeg 0.4.9
/// and later recover it themselves. A size limit is not bypassed by that fallback.
#[test]
fn a_jpeg_with_damaged_data_still_opens() {
    use rusty_jpeg::decode::{Decoder, Warning};
    let rgb = image::RgbImage::from_fn(64, 48, |x, y| Rgb([((x * 37) ^ (y * 11)) as u8, (y * 29) as u8, (x * y) as u8]));
    let jpeg = encode_jpeg_rgb8(64, 48, rgb.as_raw(), 85).unwrap();
    let sos = jpeg.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();
    let damaged = (sos + 20..jpeg.len() - 2)
        .map(|i| {
            let mut d = jpeg.clone();
            d[i] ^= 0x10;
            d
        })
        .find(|d| {
            let mut dec = Decoder::new(&d[..]);
            let bad_code = dec.decode().is_ok() && dec.warnings().contains(&Warning::BadHuffmanCode);
            bad_code && image::load_from_memory_with_format(d, ImageFormat::Jpeg).is_ok()
        })
        .unwrap();
    let mut dec = Decoder::new(&damaged[..]);
    dec.decode().unwrap();
    assert!(damaged_data(&jpeg_damage(&dec).unwrap_err()));
    let img = load(&damaged).unwrap();
    assert_eq!((img.width(), img.height()), (64, 48));
    // zune-jpeg's picture, not rusty_jpeg's repair of it.
    assert_eq!(img, image::load_from_memory_with_format(&damaged, ImageFormat::Jpeg).unwrap());
    let mut limits = Limits::default();
    limits.max_image_height = Some(47);
    assert!(decode(&damaged, &limits).is_err());
}

/// A 64×64 colour gradient as JPEG, with a restart marker after every MCU when `restart`.
fn gradient_jpeg(restart: bool) -> Vec<u8> {
    let rgb: Vec<u8> = (0..64u32).flat_map(|y| (0..64u32).flat_map(move |x| [(x * 4) as u8, (y * 4) as u8, ((x + y) * 2) as u8])).collect();
    let mut out = Vec::new();
    let mut enc = rusty_jpeg::encode::Encoder::new(&mut out, 90);
    if restart {
        enc.set_restart_interval(1);
    }
    enc.encode(&rgb, 64, 64, rusty_jpeg::encode::ColorType::Rgb).unwrap();
    out
}

/// Offsets of the first SOS marker and of the first byte of its entropy-coded data.
fn first_scan(j: &[u8]) -> (usize, usize) {
    let sos = j.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();
    (sos, sos + 2 + usize::from(u16::from_be_bytes([j[sos + 2], j[sos + 3]])))
}

/// rusty_jpeg 0.4.14 on its own (it recovers by default): its pixels and what it repaired.
fn rusty_alone(data: &[u8]) -> (Vec<u8>, Vec<rusty_jpeg::decode::Warning>) {
    let mut dec = rusty_jpeg::decode::Decoder::new(data);
    let px = dec.decode().expect("rusty_jpeg recovers it");
    (px, dec.warnings().to_vec())
}

/// What rusty_jpeg 0.4.7 read past (a file cut short, through the end-of-image retry; stray bytes
/// between segments, silently) stays with rusty_jpeg: not refused, not sent to zune-jpeg.
#[test]
fn a_jpeg_cut_short_or_with_stray_bytes_stays_with_rusty_jpeg_as_with_0_4_7() {
    use rusty_jpeg::decode::Warning;
    let whole = gradient_jpeg(false);
    let image = load(&whole).unwrap();
    // Only the end-of-image marker missing: the same picture.
    let no_eoi = &whole[..whole.len() - 2];
    assert!(rusty_alone(no_eoi).1.contains(&Warning::Truncated));
    assert_eq!(load(no_eoi).unwrap(), image);
    // Cut in the middle of the scan: opens at full size, as rusty_jpeg decodes it.
    let (sos, data) = first_scan(&whole);
    let cut = &whole[..data + (whole.len() - data) / 2];
    let (px, warnings) = rusty_alone(cut);
    assert!(warnings.contains(&Warning::Truncated));
    let picture = load(cut).unwrap();
    assert_eq!((picture.width(), picture.height()), (64, 64));
    assert_eq!(picture.as_bytes(), &px[..]);
    // Bytes between two segments: skipped, the same picture.
    let stray = [&whole[..sos], &[0x5A; 16][..], &whole[sos..]].concat();
    assert!(rusty_alone(&stray).1.contains(&Warning::ExtraneousBytes));
    assert_eq!(load(&stray).unwrap(), image);
}

/// Restart markers out of step: rusty_jpeg 0.4.14 resynchronises, 0.4.7 refused the picture, and
/// so does DesignCraft still (only a bad Huffman code goes to zune-jpeg).
#[test]
fn a_jpeg_with_restart_markers_out_of_step_is_refused_as_with_0_4_7() {
    let mut swapped = gradient_jpeg(true);
    let (_, data) = first_scan(&swapped);
    let rst: Vec<usize> = (data..swapped.len() - 1).filter(|&i| swapped[i] == 0xFF && (0xD0..=0xD7).contains(&swapped[i + 1])).take(2).collect();
    assert_eq!(rst.len(), 2);
    swapped.swap(rst[0] + 1, rst[1] + 1);
    assert!(rusty_alone(&swapped).1.contains(&rusty_jpeg::decode::Warning::RestartMarkerMismatch));
    assert!(load(&swapped).is_err());
}

/// An arithmetic-coded frame (SOF9) is refused as rusty_jpeg 0.4.7 refused it, at the header
/// already, though 0.4.14 reads its header: PDF export couldn't embed such a picture.
#[test]
fn an_arithmetic_coded_jpeg_is_refused_as_with_0_4_7() {
    let mut j = gradient_jpeg(false);
    let sof = j.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
    j[sof + 1] = 0xC9;
    let mut dec = rusty_jpeg::decode::Decoder::new(&j[..]);
    dec.read_info().expect("rusty_jpeg 0.4.14 reads an SOF9 header");
    assert!(dec.frame_header().unwrap().arithmetic_coding);
    assert_eq!(dimensions(&j), None);
    assert_eq!(color_type(&j), None);
    assert!(load(&j).is_err());
}

/// A four-channel JPEG whose data has a bad Huffman code is not decoded to inks by rusty_jpeg's
/// repair (0.4.7 refused it there too): `decode_rgba` goes on to `picture`, as before. An intact one
/// and one only missing its end-of-image marker still give the same inks.
#[test]
fn a_damaged_cmyk_jpeg_is_left_to_picture_as_with_0_4_7() {
    use rusty_jpeg::decode::{Decoder, Warning};
    let cmyk: Vec<u8> = (0..48u32).flat_map(|y| (0..64u32).flat_map(move |x| [(x * 4) as u8, (y * 5) as u8, ((x ^ y) * 3) as u8, 40])).collect();
    let mut whole = Vec::new();
    rusty_jpeg::encode::Encoder::new(&mut whole, 85).encode(&cmyk, 64, 48, rusty_jpeg::encode::ColorType::Cmyk).unwrap();
    let inks = crate::jpeg::decode_cmyk(&whole).expect("an intact CMYK JPEG decodes to inks").0;
    assert_eq!((inks.width, inks.height), (64, 48));
    assert_eq!(crate::jpeg::decode_cmyk(&whole[..whole.len() - 2]).expect("missing EOI").0, inks);
    let (sos, _) = first_scan(&whole);
    let damaged = (sos + 20..whole.len() - 2)
        .map(|i| {
            let mut d = whole.clone();
            d[i] ^= 0x10;
            d
        })
        .find(|d| {
            let mut dec = Decoder::new(&d[..]);
            dec.decode().is_ok() && dec.warnings().contains(&Warning::BadHuffmanCode)
        })
        .unwrap();
    assert!(crate::jpeg::decode_cmyk(&damaged).is_none());
}
