//! The icon of an embedded file written without one.
//!
//! [MS-ONE] 2.2.32 says the PictureContainer of a jcidEmbeddedFileNode (the icon shown for the
//! attachment) MUST be set, and every embedded file of the maintainer's own files has one
//! (observed). A file the tree holds without an icon (a NoteCraft attachment) gets this one:
//! a plain sheet of paper with a folded corner and three text lines, drawn here in code (an
//! original drawing, 32 by 32 pixels, PNG with stored deflate blocks).

use super::crc::crc32;

/// Side of the icon in pixels.
pub const ICON_SIZE: u32 = 32;
/// Side of the icon in half inches (a third of an inch at 96 dpi).
pub const ICON_HALF_INCHES: f32 = 2.0 / 3.0;

/// RGBA of the pixel at (x, y).
fn pixel(x: u32, y: u32) -> [u8; 4] {
    const BORDER: [u8; 4] = [0x6B, 0x72, 0x80, 0xFF];
    const PAPER: [u8; 4] = [0xFF, 0xFF, 0xFF, 0xFF];
    const FOLD: [u8; 4] = [0xD1, 0xD5, 0xDB, 0xFF];
    const LINE: [u8; 4] = [0x3F, 0x7F, 0xBF, 0xFF];
    const NONE: [u8; 4] = [0, 0, 0, 0];
    // The sheet: x 6..=25, y 2..=29; the top right corner (7 pixels) is folded.
    if !(6..=25).contains(&x) || !(2..=29).contains(&y) {
        return NONE;
    }
    let (dx, dy) = (x - 6, y - 2);
    // Cut corner: pixels right of the diagonal in the top right square are outside the sheet.
    let corner = 7;
    if dx > 19 - corner && dy < corner {
        let rx = dx - (19 - corner);
        if rx > dy + 1 {
            return NONE;
        }
        if rx == dy + 1 || dy == corner - 1 || dx == 19 {
            return BORDER;
        }
        return FOLD;
    }
    if dx == 0 || dx == 19 || dy == 0 || dy == 27 {
        return BORDER;
    }
    if (4..=15).contains(&dx) && matches!(dy, 11 | 15 | 19) {
        return LINE;
    }
    PAPER
}

/// The icon as PNG bytes.
pub fn file_icon_png() -> Vec<u8> {
    let w = ICON_SIZE;
    let mut raw: Vec<u8> = Vec::with_capacity((w * (w * 4 + 1)) as usize);
    for y in 0..w {
        raw.push(0);
        for x in 0..w {
            raw.extend_from_slice(&pixel(x, y));
        }
    }
    // zlib stream of stored blocks (the raw data is under 64 KiB).
    let mut z: Vec<u8> = vec![0x78, 0x01, 0x01];
    let n = u16::try_from(raw.len()).unwrap_or(u16::MAX);
    z.extend_from_slice(&n.to_le_bytes());
    z.extend_from_slice(&(!n).to_le_bytes());
    z.extend_from_slice(&raw);
    let (mut a, mut b) = (1u32, 0u32);
    for v in &raw {
        a = (a + u32::from(*v)) % 65_521;
        b = (b + a) % 65_521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());

    let mut out: Vec<u8> = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let mut body = kind.to_vec();
        body.extend_from_slice(data);
        out.extend_from_slice(&body);
        out.extend_from_slice(&crc32(&body).to_be_bytes());
    };
    let mut ihdr: Vec<u8> = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    chunk(b"IHDR", &ihdr);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_icon_is_a_png_of_the_stated_size() {
        let p = file_icon_png();
        assert_eq!(&p[..8], &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]);
        assert_eq!(&p[12..16], b"IHDR");
        assert_eq!(u32::from_be_bytes([p[16], p[17], p[18], p[19]]), ICON_SIZE);
        assert_eq!(u32::from_be_bytes([p[20], p[21], p[22], p[23]]), ICON_SIZE);
        let sniffed = crate::model::sniff_image(&p);
        assert_eq!(sniffed, crate::tree::ImageFormat::Png);
    }
}
