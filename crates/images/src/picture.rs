//! Raster pictures read and written with the Remade With Rust codecs: PNG with `rusty_png`, JPEG
//! with `rusty_jpeg`, GIF with `rusty_gif` and WebP with `rusty_webp`. Every size read, decode,
//! colour-type or ICC query and PNG or JPEG write in DesignCraft's own code comes through here.
//!
//! `image` stays as the pixel container (`DynamicImage`) and for TIFF and BMP. Decoding returns
//! what `image` 0.25's own decoders returned (the same `DynamicImage` variant: 16-bit PNGs stay
//! 16-bit, a WebP without alpha is RGB, a GIF is its first frame on the full canvas, a JPEG is grey
//! or RGB) and honours the same `image::Limits`, so everything downstream is unchanged. JPEG pixels
//! differ from `image`'s (zune-jpeg) by a few levels: the two decoders round the IDCT and the chroma
//! upsampling differently. A JPEG with a bad Huffman code in its entropy-coded data, which
//! rusty_jpeg 0.4.7 refused and zune-jpeg conceals, still goes to `image` (and so does one cut
//! short that rusty_jpeg can't finish either), so it opens as it did before: rusty_jpeg 0.4.9 and
//! later recover such a file themselves and say what they repaired, and [`jpeg_damage`] sends it on.

use std::io::{Cursor, Write};

use image::{ColorType, DynamicImage, ExtendedColorType, ImageBuffer, ImageDecoder, ImageFormat, Limits, Luma, LumaA, Rgb, Rgba};

/// Width and height from the file's header, without decoding the pixels. `None` for data that
/// is not a picture `image` recognises, or whose header doesn't parse.
pub fn dimensions(data: &[u8]) -> Option<(u32, u32)> {
    match image::guess_format(data).ok()? {
        ImageFormat::Png => {
            let reader = png_reader(data, &Limits::default())?;
            Some((reader.info().width, reader.info().height))
        }
        ImageFormat::Gif => {
            let dec = rusty_gif::DecodeOptions::new().read_info(Cursor::new(data)).ok()?;
            Some((u32::from(dec.width()), u32::from(dec.height())))
        }
        ImageFormat::WebP => rusty_webp::WebPDecoder::new(Cursor::new(data)).ok().map(|d| d.dimensions()),
        ImageFormat::Jpeg => {
            let mut dec = rusty_jpeg::decode::Decoder::new(data);
            dec.read_info().ok()?;
            jpeg_takes(&dec).ok().map(|i| (u32::from(i.width), u32::from(i.height)))
        }
        _ => image::ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?.into_dimensions().ok(),
    }
}

/// A PNG reader past the chunks before the pixel data (palette, transparency, ICC and the rest),
/// as `image` read it: samples expanded to 8 bits, 16-bit samples kept.
fn png_reader<'a>(data: &'a [u8], limits: &Limits) -> Option<rusty_png::Reader<Cursor<&'a [u8]>>> {
    let max_bytes = usize::try_from(limits.max_alloc.unwrap_or(u64::MAX)).unwrap_or(usize::MAX);
    let mut dec = rusty_png::Decoder::new_with_limits(Cursor::new(data), rusty_png::Limits { bytes: max_bytes });
    dec.set_transformations(rusty_png::Transformations::EXPAND);
    dec.read_info().ok()
}

/// The colour type `image` 0.25's decoder reported for the picture (before conversion), `None` when
/// it can't be read. PNG gives its expanded type, GIF RGBA, WebP RGB or RGBA.
pub fn color_type(data: &[u8]) -> Option<ColorType> {
    use rusty_png::BitDepth;
    match image::guess_format(data).ok()? {
        ImageFormat::Png => {
            let reader = png_reader(data, &Limits::default())?;
            let (color, depth) = reader.output_color_type();
            let sixteen = depth == BitDepth::Sixteen;
            Some(match color {
                rusty_png::ColorType::Grayscale if sixteen => ColorType::L16,
                rusty_png::ColorType::Grayscale => ColorType::L8,
                rusty_png::ColorType::GrayscaleAlpha if sixteen => ColorType::La16,
                rusty_png::ColorType::GrayscaleAlpha => ColorType::La8,
                rusty_png::ColorType::Rgb if sixteen => ColorType::Rgb16,
                rusty_png::ColorType::Rgb => ColorType::Rgb8,
                rusty_png::ColorType::Rgba if sixteen => ColorType::Rgba16,
                rusty_png::ColorType::Rgba => ColorType::Rgba8,
                rusty_png::ColorType::Indexed => return None,
            })
        }
        ImageFormat::Gif => rusty_gif::DecodeOptions::new().read_info(Cursor::new(data)).ok().map(|_| ColorType::Rgba8),
        ImageFormat::WebP => {
            let d = rusty_webp::WebPDecoder::new(Cursor::new(data)).ok()?;
            Some(if d.has_alpha() { ColorType::Rgba8 } else { ColorType::Rgb8 })
        }
        // Grey stays grey; YCbCr, RGB, CMYK and YCCK decode to RGB.
        ImageFormat::Jpeg => {
            let mut dec = rusty_jpeg::decode::Decoder::new(data);
            dec.read_info().ok()?;
            Some(match jpeg_takes(&dec).ok()?.pixel_format {
                rusty_jpeg::decode::PixelFormat::L8 => ColorType::L8,
                rusty_jpeg::decode::PixelFormat::L16 => ColorType::L16,
                rusty_jpeg::decode::PixelFormat::RGB24 | rusty_jpeg::decode::PixelFormat::CMYK32 => ColorType::Rgb8,
            })
        }
        _ => Some(image::ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?.into_decoder().ok()?.color_type()),
    }
}

/// The ICC profile embedded in a PNG (iCCP), GIF (ICCRGBG1 extension), WebP (ICCP), JPEG or TIFF.
pub fn icc_profile(data: &[u8]) -> Option<Vec<u8>> {
    match image::guess_format(data).ok()? {
        ImageFormat::Png => png_reader(data, &Limits::default())?.info().icc_profile.as_ref().map(|p| p.to_vec()),
        ImageFormat::Gif => rusty_gif::DecodeOptions::new().read_info(Cursor::new(data)).ok()?.icc_profile().map(<[u8]>::to_vec),
        ImageFormat::WebP => rusty_webp::WebPDecoder::new(Cursor::new(data)).ok()?.icc_profile().ok().flatten(),
        ImageFormat::Jpeg => {
            let mut dec = rusty_jpeg::decode::Decoder::new(data);
            dec.read_info().ok()?;
            jpeg_takes(&dec).ok()?;
            dec.icc_profile()
        }
        _ => image::ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?.into_decoder().ok()?.icc_profile().ok().flatten(),
    }
}

/// Decodes a picture of any supported format within `limits` (width, height and allocation caps,
/// as `image::ImageReader::limits` applied them).
pub fn decode(data: &[u8], limits: &Limits) -> Result<DynamicImage, String> {
    match image::guess_format(data).map_err(|e| e.to_string())? {
        ImageFormat::Png => decode_png(data, limits),
        ImageFormat::Gif => decode_gif(data, limits),
        ImageFormat::WebP => decode_webp(data, limits),
        ImageFormat::Jpeg => decode_jpeg(data, limits),
        _ => {
            let mut reader = image::ImageReader::new(Cursor::new(data)).with_guessed_format().map_err(|e| e.to_string())?;
            reader.limits(limits.clone());
            reader.decode().map_err(|e| e.to_string())
        }
    }
}

/// [`decode`] with `image`'s default limits: the replacement for `image::load_from_memory`.
pub fn load(data: &[u8]) -> Result<DynamicImage, String> {
    decode(data, &Limits::default())
}

fn check_limits(limits: &Limits, width: u32, height: u32, bytes: u64) -> Result<(), String> {
    if limits.max_image_width.is_some_and(|m| width > m) || limits.max_image_height.is_some_and(|m| height > m) {
        return Err(format!("picture is {width}×{height}, over the size limit"));
    }
    if limits.max_alloc.is_some_and(|m| bytes > m) {
        return Err("picture cannot be decoded within the memory limit".into());
    }
    Ok(())
}

fn bad_size() -> String {
    "picture pixel buffer does not match its size".into()
}

/// A PNG (only) within `limits`.
fn decode_png(data: &[u8], limits: &Limits) -> Result<DynamicImage, String> {
    use rusty_png::{BitDepth, ColorType};
    let max_bytes = usize::try_from(limits.max_alloc.unwrap_or(u64::MAX)).unwrap_or(usize::MAX);
    let mut dec = rusty_png::Decoder::new_with_limits(Cursor::new(data), rusty_png::Limits { bytes: max_bytes });
    // EXPAND: palette to RGB(A), low bit depths to 8 and tRNS to alpha; 16-bit samples are kept.
    dec.set_transformations(rusty_png::Transformations::EXPAND);
    let mut reader = dec.read_info().map_err(|e| e.to_string())?;
    let (color, depth) = reader.output_color_type();
    let (width, height) = (reader.info().width, reader.info().height);
    check_limits(limits, width, height, reader.output_buffer_size() as u64)?;
    let mut buf = vec![0; reader.output_buffer_size()];
    let out = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
    buf.truncate(out.buffer_size());
    let image = match (color, depth) {
        (ColorType::Grayscale, BitDepth::Eight) => {
            DynamicImage::ImageLuma8(ImageBuffer::<Luma<u8>, _>::from_raw(width, height, buf).ok_or_else(bad_size)?)
        }
        (ColorType::GrayscaleAlpha, BitDepth::Eight) => {
            DynamicImage::ImageLumaA8(ImageBuffer::<LumaA<u8>, _>::from_raw(width, height, buf).ok_or_else(bad_size)?)
        }
        (ColorType::Rgb, BitDepth::Eight) => DynamicImage::ImageRgb8(ImageBuffer::<Rgb<u8>, _>::from_raw(width, height, buf).ok_or_else(bad_size)?),
        (ColorType::Rgba, BitDepth::Eight) => {
            DynamicImage::ImageRgba8(ImageBuffer::<Rgba<u8>, _>::from_raw(width, height, buf).ok_or_else(bad_size)?)
        }
        (color, BitDepth::Sixteen) => {
            // PNG samples are big-endian; image keeps them as native u16.
            let samples: Vec<u16> = buf.as_chunks::<2>().0.iter().map(|&c| u16::from_be_bytes(c)).collect();
            match color {
                ColorType::Grayscale => {
                    DynamicImage::ImageLuma16(ImageBuffer::<Luma<u16>, _>::from_raw(width, height, samples).ok_or_else(bad_size)?)
                }
                ColorType::GrayscaleAlpha => {
                    DynamicImage::ImageLumaA16(ImageBuffer::<LumaA<u16>, _>::from_raw(width, height, samples).ok_or_else(bad_size)?)
                }
                ColorType::Rgb => DynamicImage::ImageRgb16(ImageBuffer::<Rgb<u16>, _>::from_raw(width, height, samples).ok_or_else(bad_size)?),
                ColorType::Rgba => DynamicImage::ImageRgba16(ImageBuffer::<Rgba<u16>, _>::from_raw(width, height, samples).ok_or_else(bad_size)?),
                other => return Err(format!("unsupported PNG colour type {other:?}")),
            }
        }
        (other, depth) => return Err(format!("unsupported PNG colour type {other:?} at {depth:?}")),
    };
    Ok(image)
}

/// The first frame of a GIF on its full canvas as RGBA (what `image`'s GIF decoder returned):
/// the frame at its offset, transparent black around it, transparent pixels keeping their
/// palette colour with alpha 0.
fn decode_gif(data: &[u8], limits: &Limits) -> Result<DynamicImage, String> {
    let mut opts = rusty_gif::DecodeOptions::new();
    opts.set_color_output(rusty_gif::ColorOutput::RGBA);
    let mut dec = opts.read_info(Cursor::new(data)).map_err(|e| e.to_string())?;
    let (width, height) = (u32::from(dec.width()), u32::from(dec.height()));
    check_limits(limits, width, height, u64::from(width) * u64::from(height) * 4)?;
    let (cw, ch) = (width as usize, height as usize);
    let mut canvas = vec![0u8; cw * ch * 4];
    let frame = dec.read_next_frame().map_err(|e| e.to_string())?.ok_or("GIF without a frame")?;
    let (fl, ft, fw) = (usize::from(frame.left), usize::from(frame.top), usize::from(frame.width));
    if fw > 0 {
        for (y, row) in frame.buffer.chunks_exact(fw * 4).enumerate() {
            let cy = ft + y;
            if cy >= ch {
                break;
            }
            let n = fw.min(cw.saturating_sub(fl));
            let at = (cy * cw + fl) * 4;
            if let (Some(dst), Some(src)) = (canvas.get_mut(at..at + n * 4), row.get(..n * 4)) {
                dst.copy_from_slice(src);
            }
        }
    }
    Ok(DynamicImage::ImageRgba8(ImageBuffer::<Rgba<u8>, _>::from_raw(width, height, canvas).ok_or_else(bad_size)?))
}

/// A WebP (still, or an animation's first frame): RGBA with alpha, RGB without.
fn decode_webp(data: &[u8], limits: &Limits) -> Result<DynamicImage, String> {
    let mut dec = rusty_webp::WebPDecoder::new(Cursor::new(data)).map_err(|e| e.to_string())?;
    let (width, height) = dec.dimensions();
    let alpha = dec.has_alpha();
    let len = dec.output_buffer_size().ok_or("WebP picture is too large")?;
    check_limits(limits, width, height, len as u64)?;
    let mut buf = vec![0u8; len];
    dec.read_image(&mut buf).map_err(|e| e.to_string())?;
    let image = if alpha {
        DynamicImage::ImageRgba8(ImageBuffer::<Rgba<u8>, _>::from_raw(width, height, buf).ok_or_else(bad_size)?)
    } else {
        DynamicImage::ImageRgb8(ImageBuffer::<Rgb<u8>, _>::from_raw(width, height, buf).ok_or_else(bad_size)?)
    };
    Ok(image)
}

/// Whether rusty_jpeg gave up on damaged data that zune-jpeg (`image`) conceals: a bad Huffman
/// code in the entropy-coded data (as [`jpeg_damage`] reports it), or data that ends before the
/// picture does.
fn damaged_data(e: &rusty_jpeg::decode::Error) -> bool {
    match e {
        rusty_jpeg::decode::Error::UnexpectedEof => true,
        rusty_jpeg::decode::Error::Format(m) => m == "failed to decode huffman code",
        _ => false,
    }
}

/// The header of a JPEG decoded here, once `read_info` has succeeded: the layouts rusty_jpeg 0.4.7
/// decoded, and no others. Arithmetic coding stays refused although 0.4.14 decodes it: PDF export
/// passes a JPEG through to krilla, which can't read it, so such a picture would show on screen and
/// be left out of the PDF. Samples wider than 8 bits stay where 0.4.7 left them: lossless grey is
/// read (`Luma16`, unscaled, as before); 12-bit DCT, wide lossless colour and two-component lossless
/// are refused, as before. rusty_jpeg 0.4.14 decodes those, but with two bytes a sample, which the
/// 8-bit buffers here would misread.
pub(crate) fn jpeg_takes(dec: &rusty_jpeg::decode::Decoder<&[u8]>) -> Result<rusty_jpeg::decode::ImageInfo, rusty_jpeg::decode::Error> {
    use rusty_jpeg::decode::{CodingProcess, Error, UnsupportedFeature};
    let frame = dec.frame_header().ok_or_else(|| Error::Format("JPEG header without a frame".into()))?;
    if frame.arithmetic_coding {
        return Err(Error::Unsupported(UnsupportedFeature::ArithmeticEntropyCoding));
    }
    if frame.precision > 8 && (frame.coding_process != CodingProcess::Lossless || frame.components != 1) {
        return Err(Error::Unsupported(UnsupportedFeature::SamplePrecision(frame.precision)));
    }
    dec.info().ok_or(Error::Unsupported(UnsupportedFeature::ComponentCount(frame.components)))
}

/// Whether a repair rusty_jpeg 0.4.9 and later make is one 0.4.7 made too, without a word: a file
/// cut short (0.4.7 read it with the end-of-image retry in [`decode_jpeg`]), a scan that ends
/// early, stray bytes between segments.
pub(crate) fn jpeg_repair_kept(w: &rusty_jpeg::decode::Warning) -> bool {
    use rusty_jpeg::decode::Warning;
    matches!(w, Warning::Truncated | Warning::SegmentEndedEarly | Warning::ExtraneousBytes)
}

/// rusty_jpeg 0.4.9 and later recover every damaged stream, as libjpeg-turbo does, and list what
/// they repaired. A picture keeps what it had with 0.4.7: the repairs of [`jpeg_repair_kept`] stay
/// with rusty_jpeg; a bad Huffman code is the error 0.4.7 stopped at, which [`damaged_data`] sends
/// to `image` (zune-jpeg); anything else (a bad arithmetic code, restart markers out of step, a
/// component with no scan at all) refuses the picture, as 0.4.7 refused those.
fn jpeg_damage(dec: &rusty_jpeg::decode::Decoder<&[u8]>) -> Result<(), rusty_jpeg::decode::Error> {
    use rusty_jpeg::decode::{Error, Warning};
    let warnings = dec.warnings();
    if warnings.contains(&Warning::BadHuffmanCode) {
        // rusty_jpeg's own words for it in strict mode, and 0.4.7's.
        return Err(Error::Format("failed to decode huffman code".into()));
    }
    match warnings.iter().find(|w| !jpeg_repair_kept(w)) {
        Some(w) => Err(Error::Format(format!("damaged JPEG: {w}"))),
        None => Ok(()),
    }
}

/// A JPEG as `image` 0.25 returned it: grey stays grey, colour (YCbCr, RGB, CMYK, YCCK) is RGB.
/// Like `image`, a file cut short (often only its end-of-image marker is missing) still opens.
/// A file with a bad Huffman code goes to `image` (zune-jpeg), which hides the damage, as it did
/// before (see [`jpeg_damage`]); any other error is the picture's.
fn decode_jpeg(data: &[u8], limits: &Limits) -> Result<DynamicImage, String> {
    use rusty_jpeg::decode::{Decoder, Error, ImageInfo, PixelFormat};
    let run = |bytes: &[u8]| -> Result<(Vec<u8>, ImageInfo), Error> {
        // Not strict: damage is decoded, then judged by `jpeg_damage`.
        let mut dec = Decoder::new(bytes);
        dec.read_info()?;
        let info = jpeg_takes(&dec)?;
        let bytes_per_pixel = match info.pixel_format {
            PixelFormat::L8 => 1,
            PixelFormat::L16 => 2,
            PixelFormat::RGB24 => 3,
            PixelFormat::CMYK32 => 4,
        };
        let bytes = u64::from(info.width) * u64::from(info.height) * bytes_per_pixel;
        check_limits(limits, u32::from(info.width), u32::from(info.height), bytes).map_err(Error::Format)?;
        if let Some(max) = limits.max_alloc {
            dec.set_max_decoding_buffer_size(usize::try_from(max).unwrap_or(usize::MAX));
        }
        let pixels = dec.decode()?;
        jpeg_damage(&dec)?;
        let info = dec.info().ok_or_else(|| Error::Format("JPEG without a frame".into()))?;
        Ok((pixels, info))
    };
    let decoded = match run(data) {
        Err(Error::UnexpectedEof) => {
            let mut padded = Vec::with_capacity(data.len() + 2);
            padded.extend_from_slice(data);
            padded.extend_from_slice(&[0xFF, 0xD9]);
            run(&padded)
        }
        other => other,
    };
    let (pixels, info) = match decoded {
        Ok(d) => d,
        Err(e) if damaged_data(&e) => {
            let mut reader = image::ImageReader::with_format(Cursor::new(data), ImageFormat::Jpeg);
            reader.limits(limits.clone());
            return reader.decode().map_err(|z| format!("{e}; {z}"));
        }
        Err(e) => return Err(e.to_string()),
    };
    let (width, height) = (u32::from(info.width), u32::from(info.height));
    let image = match info.pixel_format {
        PixelFormat::L8 => DynamicImage::ImageLuma8(ImageBuffer::<Luma<u8>, _>::from_raw(width, height, pixels).ok_or_else(bad_size)?),
        PixelFormat::L16 => {
            let samples: Vec<u16> = pixels.as_chunks::<2>().0.iter().map(|&c| u16::from_ne_bytes(c)).collect();
            DynamicImage::ImageLuma16(ImageBuffer::<Luma<u16>, _>::from_raw(width, height, samples).ok_or_else(bad_size)?)
        }
        PixelFormat::RGB24 => DynamicImage::ImageRgb8(ImageBuffer::<Rgb<u8>, _>::from_raw(width, height, pixels).ok_or_else(bad_size)?),
        PixelFormat::CMYK32 => {
            // Ink amounts (0 = no ink), converted naively to RGB without ICC as zune-jpeg did
            // (crate::decode_rgba converts CMYK through its profile before it gets here).
            let rgb = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|&[c, m, y, k]| {
                    let k = 255 - u32::from(k);
                    let f = |ink: u8| ((255 - u32::from(ink)) * k / 255) as u8;
                    [f(c), f(m), f(y)]
                })
                .collect();
            DynamicImage::ImageRgb8(ImageBuffer::<Rgb<u8>, _>::from_raw(width, height, rgb).ok_or_else(bad_size)?)
        }
    };
    Ok(image)
}

/// 8-bit RGB as a baseline JPEG at `quality` (1-100). Chroma is kept at full resolution (4:4:4)
/// and the JFIF density is a 1:1 aspect ratio, as `image` 0.25's encoder wrote them.
pub fn encode_jpeg_rgb8(width: u32, height: u32, rgb: &[u8], quality: u8) -> Result<Vec<u8>, String> {
    let (Ok(w), Ok(h)) = (u16::try_from(width), u16::try_from(height)) else {
        return Err(format!("a {width}×{height} picture is too large for JPEG"));
    };
    if rgb.len() as u64 != u64::from(width) * u64::from(height) * 3 {
        return Err(bad_size());
    }
    let mut out = Vec::new();
    let mut enc = rusty_jpeg::encode::Encoder::new(&mut out, quality.clamp(1, 100));
    enc.set_sampling_factor(rusty_jpeg::encode::SamplingFactor::R_4_4_4);
    enc.encode(rgb, w, h, rusty_jpeg::encode::ColorType::Rgb).map_err(|e| e.to_string())?;
    Ok(out)
}

/// 8-bit grey as a baseline single-component JPEG at `quality` (1-100), with a 1:1 JFIF density,
/// as `image` 0.25's encoder wrote an `L8` picture.
pub fn encode_jpeg_luma8(width: u32, height: u32, grey: &[u8], quality: u8) -> Result<Vec<u8>, String> {
    let (Ok(w), Ok(h)) = (u16::try_from(width), u16::try_from(height)) else {
        return Err(format!("a {width}×{height} picture is too large for JPEG"));
    };
    if grey.len() as u64 != u64::from(width) * u64::from(height) {
        return Err(bad_size());
    }
    let mut out = Vec::new();
    let enc = rusty_jpeg::encode::Encoder::new(&mut out, quality.clamp(1, 100));
    enc.encode(grey, w, h, rusty_jpeg::encode::ColorType::Luma).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Writes `pixels` (laid out as `image` lays out `color`: 16-bit samples native-endian) as a PNG
/// with the settings `image` 0.25 used by default (fast deflate, adaptive filter). 8- and 16-bit
/// grey, grey+alpha, RGB and RGBA, as `image`'s PNG encoder accepted.
pub fn write_png<W: Write>(w: W, width: u32, height: u32, color: ExtendedColorType, pixels: &[u8]) -> Result<(), String> {
    use rusty_png::{BitDepth, ColorType};
    let (ct, depth) = match color {
        ExtendedColorType::L8 => (ColorType::Grayscale, BitDepth::Eight),
        ExtendedColorType::La8 => (ColorType::GrayscaleAlpha, BitDepth::Eight),
        ExtendedColorType::Rgb8 => (ColorType::Rgb, BitDepth::Eight),
        ExtendedColorType::Rgba8 => (ColorType::Rgba, BitDepth::Eight),
        ExtendedColorType::L16 => (ColorType::Grayscale, BitDepth::Sixteen),
        ExtendedColorType::La16 => (ColorType::GrayscaleAlpha, BitDepth::Sixteen),
        ExtendedColorType::Rgb16 => (ColorType::Rgb, BitDepth::Sixteen),
        ExtendedColorType::Rgba16 => (ColorType::Rgba, BitDepth::Sixteen),
        other => return Err(format!("a {other:?} picture can't be written as PNG")),
    };
    let expected = u64::from(width) * u64::from(height) * u64::from(color.bits_per_pixel()) / 8;
    if pixels.len() as u64 != expected {
        return Err(bad_size());
    }
    let mut enc = rusty_png::Encoder::new(w, width, height);
    enc.set_color(ct);
    enc.set_depth(depth);
    enc.set_compression(rusty_png::Compression::Fast);
    enc.set_adaptive_filter(rusty_png::AdaptiveFilterType::Adaptive);
    let mut writer = enc.write_header().map_err(|e| e.to_string())?;
    if depth == BitDepth::Sixteen {
        // PNG samples are big-endian.
        let be: Vec<u8> = pixels.as_chunks::<2>().0.iter().flat_map(|&c| u16::from_ne_bytes(c).to_be_bytes()).collect();
        writer.write_image_data(&be).map_err(|e| e.to_string())?;
    } else {
        writer.write_image_data(pixels).map_err(|e| e.to_string())?;
    }
    writer.finish().map_err(|e| e.to_string())
}

/// `img` as PNG bytes: the replacement for `write_to(.., ImageFormat::Png)`.
pub fn encode_png(img: &DynamicImage) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    write_png(&mut out, img.width(), img.height(), img.color().into(), img.as_bytes())?;
    Ok(out)
}

/// Straight 8-bit RGBA as PNG bytes.
pub fn encode_png_rgba8(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    write_png(&mut out, width, height, ExtendedColorType::Rgba8, pixels)?;
    Ok(out)
}

/// Straight 8-bit RGBA as a single-frame GIF, as `image` 0.25's `GifEncoder` wrote it (quantised
/// by `rusty_gif` at speed 1, disposed to the background).
pub fn encode_gif_rgba8(width: u32, height: u32, pixels: &[u8]) -> Result<Vec<u8>, String> {
    let (Ok(w), Ok(h)) = (u16::try_from(width), u16::try_from(height)) else { return Err("the picture is too large for a GIF".into()) };
    if pixels.len() as u64 != u64::from(width) * u64::from(height) * 4 {
        return Err(bad_size());
    }
    let mut px = pixels.to_vec();
    let mut frame = rusty_gif::Frame::from_rgba_speed(w, h, &mut px, 1);
    frame.dispose = rusty_gif::DisposalMethod::Background;
    let mut out = Vec::new();
    {
        let mut enc = rusty_gif::Encoder::new(&mut out, w, h, &[]).map_err(|e| e.to_string())?;
        enc.write_frame(&frame).map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// 8-bit grey, grey+alpha, RGB or RGBA as a lossless WebP (what `image`'s `WebPEncoder` wrote;
/// rusty_webp's encoder finds more redundancy, so the bytes differ and the pixels don't).
pub fn encode_webp(width: u32, height: u32, color: ExtendedColorType, pixels: &[u8]) -> Result<Vec<u8>, String> {
    let ct = match color {
        ExtendedColorType::L8 => rusty_webp::ColorType::L8,
        ExtendedColorType::La8 => rusty_webp::ColorType::La8,
        ExtendedColorType::Rgb8 => rusty_webp::ColorType::Rgb8,
        ExtendedColorType::Rgba8 => rusty_webp::ColorType::Rgba8,
        other => return Err(format!("a {other:?} picture can't be written as WebP")),
    };
    let expected = u64::from(width) * u64::from(height) * u64::from(color.bits_per_pixel()) / 8;
    if pixels.len() as u64 != expected {
        return Err(bad_size());
    }
    let mut out = Vec::new();
    rusty_webp::WebPEncoder::new(&mut out).encode(pixels, width, height, ct).map_err(|e| e.to_string())?;
    Ok(out)
}

#[cfg(test)]
#[path = "picture_tests.rs"]
mod tests;
