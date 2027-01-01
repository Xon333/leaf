use std::io::{self, Write};
use std::time::{Duration, Instant};

use base64::Engine;
use image::RgbaImage;
use ratatui::layout::Rect;

const CHUNK: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Image {
    pub id: u32,
    pub cols: u16,
    pub rows: u16,
    pub layer: i32,
    pub crop: Option<Crop>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Crop {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Default)]
pub struct Kitty {
    next_id: u32,
    pending: Vec<u8>,
    placed: Vec<(u32, Rect, Option<Crop>)>,
    freed: Vec<u32>,
    retired: Vec<(u32, Option<Instant>)>,
}

const LINGER: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encoded {
    width: u32,
    height: u32,
    format: u8,
    base64: String,
}

impl Encoded {
    fn new(width: u32, height: u32, format: u8, raw: &[u8]) -> Option<Encoded> {
        let compressed = compress(raw)?;
        Some(Encoded {
            width,
            height,
            format,
            base64: base64::engine::general_purpose::STANDARD.encode(compressed),
        })
    }

    pub fn rgba(pixels: &RgbaImage) -> Option<Encoded> {
        let (width, height) = pixels.dimensions();
        Encoded::new(width, height, 32, pixels.as_raw())
    }

    pub fn bgra(width: u32, height: u32, bgra: &[u8]) -> Option<Encoded> {
        let pixels = u64::from(width) * u64::from(height);
        if width == 0 || height == 0 || bgra.len() % 4 != 0 || bgra.len() as u64 / 4 != pixels {
            return None;
        }
        Encoded::new(
            width,
            height,
            24,
            &to_rgb(bgra, width as usize, height as usize)?,
        )
    }

    pub fn bgra_see_through(width: u32, height: u32, bgra: &[u8]) -> Option<Encoded> {
        if bgra.as_chunks::<4>().0.iter().all(|p| p[3] == u8::MAX) {
            return Encoded::bgra(width, height, bgra);
        }
        let pixels = u64::from(width) * u64::from(height);
        if width == 0
            || height == 0
            || !bgra.len().is_multiple_of(4)
            || bgra.len() as u64 / 4 != pixels
        {
            return None;
        }
        Encoded::new(
            width,
            height,
            32,
            &to_straight_rgba(bgra, width as usize, height as usize)?,
        )
    }
}

#[cfg(not(target_os = "macos"))]
fn to_straight_rgba(bgra: &[u8], _: usize, _: usize) -> Option<Vec<u8>> {
    let mut rgba = Vec::with_capacity(bgra.len());
    for &[b, g, r, a] in bgra.as_chunks::<4>().0 {
        let straight = |c: u8| match a {
            0 => 0,
            _ => ((u16::from(c) * 255 + u16::from(a) / 2) / u16::from(a)).min(255) as u8,
        };
        rgba.extend_from_slice(&[straight(r), straight(g), straight(b), a]);
    }
    Some(rgba)
}

#[cfg(target_os = "macos")]
fn to_straight_rgba(bgra: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    use std::ffi::c_void;

    #[repr(C)]
    struct Buffer {
        data: *mut c_void,
        height: usize,
        width: usize,
        row_bytes: usize,
    }

    #[link(name = "Accelerate", kind = "framework")]
    unsafe extern "C" {
        fn vImageUnpremultiplyData_RGBA8888(
            src: *const Buffer,
            dst: *const Buffer,
            flags: u32,
        ) -> isize;
        fn vImagePermuteChannels_ARGB8888(
            src: *const Buffer,
            dst: *const Buffer,
            map: *const u8,
            flags: u32,
        ) -> isize;
    }

    const DO_NOT_TILE: u32 = 16;
    let mut rgba = bgra.to_vec();
    let buffer = Buffer {
        data: rgba.as_mut_ptr().cast(),
        height,
        width,
        row_bytes: width * 4,
    };
    let order = [2u8, 1, 0, 3];
    unsafe {
        if vImageUnpremultiplyData_RGBA8888(&buffer, &buffer, DO_NOT_TILE) != 0
            || vImagePermuteChannels_ARGB8888(&buffer, &buffer, order.as_ptr(), DO_NOT_TILE) != 0
        {
            return None;
        }
    }
    Some(rgba)
}

#[cfg(not(target_os = "macos"))]
fn to_rgb(bgra: &[u8], _: usize, _: usize) -> Option<Vec<u8>> {
    let mut rgb = Vec::with_capacity(bgra.len() / 4 * 3);
    for &[b, g, r, _] in bgra.as_chunks::<4>().0 {
        rgb.extend_from_slice(&[r, g, b]);
    }
    Some(rgb)
}

#[cfg(target_os = "macos")]
fn to_rgb(bgra: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    use std::ffi::c_void;

    #[repr(C)]
    struct Buffer {
        data: *mut c_void,
        height: usize,
        width: usize,
        row_bytes: usize,
    }

    #[link(name = "Accelerate", kind = "framework")]
    unsafe extern "C" {
        fn vImageConvert_BGRA8888toRGB888(
            src: *const Buffer,
            dst: *const Buffer,
            flags: u32,
        ) -> isize;
    }

    const DO_NOT_TILE: u32 = 16;
    let length = bgra.len() / 4 * 3;
    let mut rgb = Vec::<u8>::with_capacity(length);
    let source = Buffer {
        data: bgra.as_ptr().cast_mut().cast(),
        height,
        width,
        row_bytes: width * 4,
    };
    let destination = Buffer {
        data: rgb.as_mut_ptr().cast(),
        height,
        width,
        row_bytes: width * 3,
    };
    unsafe {
        if vImageConvert_BGRA8888toRGB888(&source, &destination, DO_NOT_TILE) != 0 {
            return None;
        }
        rgb.set_len(length);
    }
    Some(rgb)
}

#[cfg(not(target_os = "macos"))]
fn compress(raw: &[u8]) -> Option<Vec<u8>> {
    let mut zlib = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    zlib.write_all(raw).ok()?;
    zlib.finish().ok()
}

#[cfg(target_os = "macos")]
fn compress(raw: &[u8]) -> Option<Vec<u8>> {
    use libc::{c_int, c_ulong};

    #[link(name = "z")]
    unsafe extern "C" {
        fn compressBound(len: c_ulong) -> c_ulong;
        fn compress2(
            out: *mut u8,
            out_len: *mut c_ulong,
            raw: *const u8,
            raw_len: c_ulong,
            level: c_int,
        ) -> c_int;
    }

    let raw_len = c_ulong::try_from(raw.len()).ok()?;
    let mut len = unsafe { compressBound(raw_len) };
    let mut bytes = Vec::with_capacity(usize::try_from(len).ok()?);
    unsafe {
        if compress2(bytes.as_mut_ptr(), &mut len, raw.as_ptr(), raw_len, 1) != 0 {
            return None;
        }
        bytes.set_len(len as usize);
    }
    Some(bytes)
}

impl Kitty {
    pub fn upload(
        &mut self,
        pixels: &RgbaImage,
        cols: u16,
        rows: u16,
        layer: i32,
    ) -> Option<Image> {
        Some(self.upload_encoded(&Encoded::rgba(pixels)?, cols, rows, layer))
    }

    pub fn upload_encoded(&mut self, encoded: &Encoded, cols: u16, rows: u16, layer: i32) -> Image {
        let Encoded {
            width,
            height,
            format,
            ..
        } = *encoded;
        self.next_id += 1;
        let id = self.next_id;
        let chunks = encoded.base64.as_bytes().chunks(CHUNK);
        let count = chunks.len();
        for (i, chunk) in chunks.enumerate() {
            let more = u8::from(i + 1 < count);
            let _ = if i == 0 {
                write!(
                    self.pending,
                    "\x1b_Ga=t,f={format},o=z,s={width},v={height},i={id},q=2,m={more};"
                )
            } else {
                write!(self.pending, "\x1b_Gm={more};")
            };
            self.pending.extend_from_slice(chunk);
            self.pending.extend_from_slice(b"\x1b\\");
        }
        Image {
            id,
            cols,
            rows,
            layer,
            crop: None,
        }
    }

    pub fn free(&mut self, image: Image) {
        self.freed.push(image.id);
    }

    pub fn retire(&mut self, image: Image) {
        self.retired.push((image.id, None));
    }

    pub fn reset(&mut self) {
        self.placed.clear();
        self.pending.extend_from_slice(b"\x1b_Ga=d,d=a,q=2\x1b\\");
        for (id, _) in self.retired.drain(..) {
            let _ = write!(self.pending, "\x1b_Ga=d,d=I,i={id},q=2\x1b\\");
        }
    }

    pub fn flush(&mut self, out: &mut impl Write, wanted: &[(Image, Rect)]) -> io::Result<()> {
        self.flush_at(out, wanted, Instant::now())
    }

    fn flush_at(
        &mut self,
        out: &mut impl Write,
        wanted: &[(Image, Rect)],
        now: Instant,
    ) -> io::Result<()> {
        let ids: Vec<(u32, Rect, Option<Crop>)> = wanted
            .iter()
            .map(|(image, rect)| (image.id, *rect, image.crop))
            .collect();
        if ids != self.placed {
            self.pending.extend_from_slice(b"\x1b7");
            for (n, (image, rect)) in wanted.iter().enumerate() {
                let placement = 1 + wanted[..n]
                    .iter()
                    .filter(|(earlier, _)| earlier.id == image.id)
                    .count();
                let crop = image.crop.map_or(String::new(), |c| {
                    format!(",x={},y={},w={},h={}", c.x, c.y, c.width, c.height)
                });
                let _ = write!(
                    self.pending,
                    "\x1b[{};{}H\x1b_Ga=p,i={},c={},r={}{crop},z={},C=1,p={placement},q=2\x1b\\",
                    rect.y + 1,
                    rect.x + 1,
                    image.id,
                    rect.width,
                    rect.height,
                    image.layer
                );
            }
            self.pending.extend_from_slice(b"\x1b8");
            for (n, (id, _, _)) in self.placed.iter().enumerate() {
                let kept = ids.iter().filter(|(kept, _, _)| kept == id).count();
                let going =
                    self.freed.contains(id) || self.retired.iter().any(|(old, _)| old == id);
                let placement = 1 + self.placed[..n]
                    .iter()
                    .filter(|(earlier, _, _)| earlier == id)
                    .count();
                if going {
                    continue;
                }
                if kept == 0 {
                    if placement == 1 {
                        let _ = write!(self.pending, "\x1b_Ga=d,d=i,i={id},q=2\x1b\\");
                    }
                } else if placement > kept {
                    let _ = write!(self.pending, "\x1b_Ga=d,d=i,i={id},p={placement},q=2\x1b\\");
                }
            }
            self.placed = ids;
        }
        for id in self.freed.drain(..) {
            let _ = write!(self.pending, "\x1b_Ga=d,d=I,i={id},q=2\x1b\\");
        }
        let everything = wanted.is_empty();
        let pending = &mut self.pending;
        self.retired.retain_mut(|(id, at)| {
            let since = *at.get_or_insert(now);
            let keep = !everything && now.duration_since(since) < LINGER;
            if !keep {
                let _ = write!(pending, "\x1b_Ga=d,d=I,i={id},q=2\x1b\\");
            }
            keep
        });
        if self.pending.is_empty() {
            return Ok(());
        }
        out.write_all(&self.pending)?;
        self.pending.clear();
        out.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flushed(kitty: &mut Kitty, wanted: &[(Image, Rect)]) -> String {
        let mut out = Vec::new();
        kitty.flush(&mut out, wanted).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn uploads_go_out_before_the_placement_and_nothing_goes_twice() {
        let mut kitty = Kitty::default();
        let image = kitty.upload(&RgbaImage::new(4, 4), 2, 1, 0).unwrap();
        let rect = Rect::new(3, 5, 2, 1);
        let first = flushed(&mut kitty, &[(image, rect)]);
        let (upload, place) = (
            first.find("a=t,f=32,o=z,s=4,v=4,i=1").unwrap(),
            first.find("\x1b[6;4H\x1b_Ga=p,i=1,c=2,r=1").unwrap(),
        );
        assert!(upload < place);
        assert_eq!(flushed(&mut kitty, &[(image, rect)]), "");
    }

    #[test]
    fn an_upload_carries_the_pixels_zlib_compressed() {
        use std::io::Read as _;
        let mut kitty = Kitty::default();
        let pixels = RgbaImage::from_fn(3, 2, |x, y| image::Rgba([x as u8, y as u8, 7, 255]));
        kitty.upload(&pixels, 2, 1, 0).unwrap();
        let out = flushed(&mut kitty, &[]);
        let payload = out
            .split_once(';')
            .and_then(|(_, rest)| rest.split_once("\x1b\\"))
            .map(|(payload, _)| payload)
            .unwrap();
        let compressed = base64::engine::general_purpose::STANDARD
            .decode(payload)
            .unwrap();
        let mut raw = Vec::new();
        flate2::read::ZlibDecoder::new(compressed.as_slice())
            .read_to_end(&mut raw)
            .unwrap();
        assert_eq!(raw, pixels.into_raw());
    }

    #[test]
    fn see_through_pixels_keep_their_alpha_and_lose_the_premultiplying() {
        use std::io::Read as _;
        let decode = |encoded: &Encoded| {
            let compressed = base64::engine::general_purpose::STANDARD
                .decode(&encoded.base64)
                .unwrap();
            let mut raw = Vec::new();
            flate2::read::ZlibDecoder::new(compressed.as_slice())
                .read_to_end(&mut raw)
                .unwrap();
            raw
        };
        let clear =
            Encoded::bgra_see_through(3, 1, &[200, 0, 0, 255, 0, 0, 64, 128, 0, 0, 0, 0]).unwrap();
        assert_eq!(clear.format, 32);
        let raw = decode(&clear);
        assert_eq!(raw[..4], [0, 0, 200, 255]);
        assert!((127..=128).contains(&raw[4]), "{raw:?}");
        assert_eq!(raw[5..], [0, 0, 128, 0, 0, 0, 0]);
        let opaque = Encoded::bgra_see_through(1, 1, &[1, 2, 3, 255]).unwrap();
        assert_eq!(opaque.format, 24);
        assert_eq!(decode(&opaque), [3, 2, 1]);
    }

    #[test]
    fn bgra_rows_encode_as_rgb_without_swapping_the_red_and_blue_channels() {
        use std::io::Read as _;
        let encoded = Encoded::bgra(
            2,
            2,
            &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16],
        )
        .unwrap();
        let compressed = base64::engine::general_purpose::STANDARD
            .decode(encoded.base64)
            .unwrap();
        let mut rgb = Vec::new();
        flate2::read::ZlibDecoder::new(compressed.as_slice())
            .read_to_end(&mut rgb)
            .unwrap();
        assert_eq!(encoded.format, 24);
        assert_eq!(rgb, [3, 2, 1, 7, 6, 5, 11, 10, 9, 15, 14, 13]);
    }

    #[test]
    fn placements_are_redrawn_once_the_screen_is_reset() {
        let mut kitty = Kitty::default();
        let image = kitty.upload(&RgbaImage::new(4, 4), 2, 1, 0).unwrap();
        let wanted = [(image, Rect::new(0, 0, 2, 1))];
        flushed(&mut kitty, &wanted);
        kitty.reset();
        assert!(flushed(&mut kitty, &wanted).contains("a=p,i=1"));
    }

    #[test]
    fn a_replaced_image_is_dropped_only_after_its_successor_is_placed() {
        let mut kitty = Kitty::default();
        let rect = Rect::new(0, 0, 4, 4);
        let old = kitty.upload(&RgbaImage::new(8, 8), 4, 4, 0).unwrap();
        flushed(&mut kitty, &[(old, rect)]);
        kitty.free(old);
        let new = kitty.upload(&RgbaImage::new(8, 8), 4, 4, 0).unwrap();
        let out = flushed(&mut kitty, &[(new, rect)]);
        let upload = out.find("a=t,f=32,o=z,s=8,v=8,i=2").unwrap();
        let place = out.find("a=p,i=2").unwrap();
        let drop = out.find("a=d,d=I,i=1").unwrap();
        assert!(upload < place && place < drop);
        assert!(!out.contains("d=a"));
    }

    #[test]
    fn a_retired_image_stays_under_its_successor_until_its_time_is_up() {
        let mut kitty = Kitty::default();
        let rect = Rect::new(0, 0, 4, 4);
        let old = kitty.upload(&RgbaImage::new(8, 8), 4, 4, 0).unwrap();
        flushed(&mut kitty, &[(old, rect)]);
        kitty.retire(old);
        let new = kitty.upload(&RgbaImage::new(8, 8), 4, 4, 1).unwrap();
        let out = flushed(&mut kitty, &[(new, rect)]);
        assert!(out.contains("a=p,i=2"));
        assert!(
            !out.contains("i=1,"),
            "the old image is left alone: {out:?}"
        );
        let mut later = Vec::new();
        kitty
            .flush_at(&mut later, &[(new, rect)], Instant::now() + LINGER)
            .unwrap();
        assert_eq!(
            String::from_utf8(later).unwrap(),
            "\x1b_Ga=d,d=I,i=1,q=2\x1b\\"
        );
    }

    #[test]
    fn the_linger_starts_when_the_successor_is_placed_not_when_retired() {
        let mut kitty = Kitty::default();
        let rect = Rect::new(0, 0, 4, 4);
        let old = kitty.upload(&RgbaImage::new(8, 8), 4, 4, 0).unwrap();
        flushed(&mut kitty, &[(old, rect)]);
        kitty.retire(old);
        let new = kitty.upload(&RgbaImage::new(8, 8), 4, 4, 1).unwrap();
        let placed = Instant::now() + LINGER * 4;
        let mut out = Vec::new();
        kitty.flush_at(&mut out, &[(new, rect)], placed).unwrap();
        let out = String::from_utf8(out).unwrap();
        assert!(
            out.contains("a=p,i=2") && !out.contains("d=I,i=1"),
            "{out:?}"
        );
        let mut later = Vec::new();
        kitty
            .flush_at(&mut later, &[(new, rect)], placed + LINGER)
            .unwrap();
        assert!(String::from_utf8(later).unwrap().contains("d=I,i=1"));
    }

    #[test]
    fn two_showings_of_one_image_get_their_own_placements() {
        let mut kitty = Kitty::default();
        let image = kitty.upload(&RgbaImage::new(4, 4), 2, 1, 0).unwrap();
        let out = flushed(
            &mut kitty,
            &[
                (image, Rect::new(0, 0, 2, 1)),
                (image, Rect::new(0, 5, 2, 1)),
            ],
        );
        assert!(out.contains("i=1,c=2,r=1,z=0,C=1,p=1,"), "{out:?}");
        assert!(out.contains("i=1,c=2,r=1,z=0,C=1,p=2,"), "{out:?}");
    }

    #[test]
    fn an_image_shown_once_instead_of_twice_loses_its_second_placement() {
        let mut kitty = Kitty::default();
        let image = kitty.upload(&RgbaImage::new(4, 4), 2, 1, 0).unwrap();
        let (top, low) = (Rect::new(0, 0, 2, 1), Rect::new(0, 5, 2, 1));
        flushed(&mut kitty, &[(image, top), (image, low)]);
        let out = flushed(&mut kitty, &[(image, low)]);
        assert!(out.contains("a=p,i=1,c=2,r=1,z=0,C=1,p=1,"), "{out:?}");
        assert!(out.contains("a=d,d=i,i=1,p=2,"), "{out:?}");
        assert!(!out.contains("a=d,d=i,i=1,q"), "the image stays: {out:?}");
    }

    #[test]
    fn retired_images_go_at_once_when_nothing_is_shown() {
        let mut kitty = Kitty::default();
        let rect = Rect::new(0, 0, 4, 4);
        let old = kitty.upload(&RgbaImage::new(8, 8), 4, 4, 0).unwrap();
        flushed(&mut kitty, &[(old, rect)]);
        kitty.retire(old);
        assert!(flushed(&mut kitty, &[]).contains("a=d,d=I,i=1"));
    }

    #[test]
    fn a_new_crop_places_the_same_image_again_without_uploading_it() {
        let mut kitty = Kitty::default();
        let image = kitty.upload(&RgbaImage::new(8, 8), 4, 4, 0).unwrap();
        let rect = Rect::new(0, 0, 4, 4);
        flushed(&mut kitty, &[(image, rect)]);
        let crop = Crop {
            x: 2,
            y: 1,
            width: 4,
            height: 4,
        };
        let out = flushed(
            &mut kitty,
            &[(
                Image {
                    crop: Some(crop),
                    ..image
                },
                rect,
            )],
        );
        assert!(
            out.contains("a=p,i=1,c=4,r=4,x=2,y=1,w=4,h=4,z=0,C=1,p=1,"),
            "{out:?}"
        );
        assert!(!out.contains("a=t") && !out.contains("a=d"), "{out:?}");
    }

    #[test]
    fn no_placeholder_glyphs_are_written() {
        let mut kitty = Kitty::default();
        let image = kitty.upload(&RgbaImage::new(64, 64), 4, 4, 0).unwrap();
        assert!(!flushed(&mut kitty, &[(image, Rect::new(0, 0, 4, 4))]).contains('\u{10EEEE}'));
    }
}
