//! CMYK and YCCK JPEGs, decoded to their ink values (the RGB path converts them with a
//! profile-free formula), with `rusty_jpeg`.

use rusty_jpeg::decode::{ColorTransform, Decoder, PixelFormat};

use crate::CmykRaster;

/// The largest decoded image, in bytes (the `image` crate's default allocation limit).
const MAX_BYTES: usize = 512 << 20;

/// A four-channel JPEG's inks (0 = no ink) and its embedded ICC profile. `None` for other JPEGs
/// and for anything that doesn't decode.
pub(crate) fn decode_cmyk(bytes: &[u8]) -> Option<(CmykRaster, Option<Vec<u8>>)> {
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return None;
    }
    let mut d = Decoder::new(bytes);
    d.read_info().ok()?;
    // 12-bit CMYK stays refused, as with rusty_jpeg 0.4.7.
    let info = crate::picture::jpeg_takes(&d).ok()?;
    if info.pixel_format != PixelFormat::CMYK32 {
        return None;
    }
    let (w, h) = (usize::from(info.width), usize::from(info.height));
    let pixels = w.checked_mul(h)?;
    if pixels.checked_mul(4)? > MAX_BYTES {
        return None;
    }
    // Adobe's APP14 transform 2 says the first three channels are YCbCr (YCCK); otherwise a
    // four-channel JPEG holds CMYK (transform 1 too, as zune-jpeg read it).
    let adobe = adobe_transform(bytes);
    // rusty_jpeg gives CMYK as 255 − the stored values (Adobe's inverted storage: the inks), and
    // YCCK as the RGB of its YCbCr channels plus 255 − K, which are the inks too. (Asking for the
    // channels as stored, `ColorTransform::None`, lays each row out as planes, C..C M..M Y..Y K..K,
    // instead of interleaving them in 0.4.6.)
    let run = |data: &[u8]| -> Result<(Vec<u8>, Option<Vec<u8>>), rusty_jpeg::decode::Error> {
        let mut d = Decoder::new(data);
        if adobe == Some(1) {
            d.set_color_transform(ColorTransform::CMYK);
        }
        d.set_max_decoding_buffer_size(MAX_BYTES);
        let px = d.decode()?;
        // rusty_jpeg 0.4.9 and later recover damaged data; a repair 0.4.7 didn't make (a bad
        // Huffman code and the rest) isn't decoded here, as 0.4.7 refused it: the file goes on to
        // `picture`, which decides as before.
        if d.warnings().iter().any(|w| !crate::picture::jpeg_repair_kept(w)) {
            return Err(rusty_jpeg::decode::Error::Format("damaged JPEG data".into()));
        }
        Ok((px, d.icc_profile()))
    };
    let (mut px, icc) = match run(bytes) {
        Ok(r) => r,
        // Cut short (often only the end-of-image marker is missing): what was decoded.
        Err(rusty_jpeg::decode::Error::UnexpectedEof) => {
            let mut padded = Vec::with_capacity(bytes.len() + 2);
            padded.extend_from_slice(bytes);
            padded.extend_from_slice(&[0xFF, 0xD9]);
            run(&padded).ok()?
        }
        Err(_) => return None,
    };
    if px.len() != pixels.checked_mul(4)? {
        return None;
    }
    if adobe.is_none() {
        // Without Adobe's APP14 marker the values are stored as ink amounts: undo the decoder's
        // inversion.
        for v in &mut px {
            *v = 255 - *v;
        }
    }
    let raster = CmykRaster { width: u32::try_from(w).ok()?, height: u32::try_from(h).ok()?, cmyk: px, alpha: None };
    Some((raster, icc))
}

/// The colour transform of an APP14 "Adobe" segment before the image data, if there is one.
fn adobe_transform(bytes: &[u8]) -> Option<u8> {
    let mut i = 2;
    while let Some(&[0xFF, marker, hi, lo]) = bytes.get(i..i + 4).and_then(|s| <&[u8; 4]>::try_from(s).ok()) {
        // Start of scan or end of image: no more header segments.
        if marker == 0xDA || marker == 0xD9 {
            return None;
        }
        let len = usize::from(u16::from_be_bytes([hi, lo]));
        // Segment: length (2), "Adobe" (5), version (2), flags0 (2), flags1 (2), transform (1).
        if marker == 0xEE && bytes.get(i + 4..i + 9) == Some(b"Adobe".as_slice()) {
            return Some(bytes.get(i + 15).copied().unwrap_or(0));
        }
        i += 2 + len;
    }
    None
}
