//! Public CDN images only. Scale near the display size, strip metadata on upload.
//! Bounded decoder adapted from FlowerPod (see licenses/FlowerPod.txt).
use crate::http::{media_url, Https, Request, Transport};
use std::{
    collections::{HashSet, VecDeque},
    io::{self, Cursor},
    sync::{mpsc, Arc},
};
const MAX_PIXELS: usize = 16_000_000;

#[derive(Default, Clone)]
pub struct Photo {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u32>,
}
impl Photo {
    pub fn pixel(&self, x: usize, y: usize) -> u32 {
        self.px[self.w * y + x]
    }
    pub fn aspect_fit(&self, w: usize, h: usize) -> (usize, usize) {
        let scale = (w as f32 / self.w as f32).min(h as f32 / self.h as f32);
        (
            (self.w as f32 * scale).round() as usize,
            (self.h as f32 * scale).round() as usize,
        )
    }
    pub fn encode(&self, limit: usize) -> io::Result<Vec<u8>> {
        dimensions(self.w, self.h)?;
        if self.px.len() != self.w * self.h {
            return Err(invalid());
        }
        let mut rgb = Vec::with_capacity(self.px.len() * 3);
        for pixel in &self.px {
            rgb.extend_from_slice(&pixel.to_be_bytes()[1..]);
        }
        for quality in [88, 76, 64, 48, 32] {
            let mut bytes = vec![];
            jpeg_encoder::Encoder::new(&mut bytes, quality)
                .encode(
                    &rgb,
                    self.w as u16,
                    self.h as u16,
                    jpeg_encoder::ColorType::Rgb,
                )
                .map_err(|_| invalid())?;
            if bytes.len() <= limit {
                return Ok(bytes);
            }
        }
        Err(invalid())
    }
}
fn invalid() -> io::Error {
    io::Error::other("Unsupported or oversized image.")
}
fn dimensions(w: usize, h: usize) -> io::Result<()> {
    if w == 0 || h == 0 || w > 8192 || h > 8192 || w * h > MAX_PIXELS {
        return Err(invalid());
    }
    Ok(())
}
struct Resize {
    w: usize,
    h: usize,
    row: usize,
    nx: Vec<usize>,
    img: Photo,
}
impl Resize {
    fn new(w: usize, h: usize, size: usize) -> io::Result<Self> {
        dimensions(w, h)?;
        let divisor = (w as f32 / size as f32)
            .max(h as f32 / (size * 2) as f32)
            .max(1.);
        let (tw, th) = (
            ((w as f32 / divisor) as usize).max(1),
            ((h as f32 / divisor) as usize).max(1),
        );
        Ok(Self {
            w,
            h,
            row: 0,
            nx: (0..tw).map(|x| (2 * x + 1) * w / (2 * tw)).collect(),
            img: Photo {
                w: tw,
                h: th,
                px: Vec::with_capacity(tw * th),
            },
        })
    }
    fn line(&mut self, y: usize, data: &[u8], ch: usize) -> io::Result<()> {
        if data.len() < self.w * ch || !(1..=4).contains(&ch) {
            return Err(invalid());
        }
        if self.row == self.img.h || (2 * self.row + 1) * self.h / (2 * self.img.h) != y {
            return Ok(());
        }
        for &x in &self.nx {
            let p = &data[x * ch..];
            let color = if ch <= 2 {
                0xff000000 | (p[0] as u32 * 0x010101)
            } else {
                u32::from_be_bytes([255, p[0], p[1], p[2]])
            };
            self.img
                .px
                .push(if ch.is_multiple_of(2) && p[ch - 1] != 255 {
                    crate::draw::lerp(0xff27262a, color, p[ch - 1] as f32 / 255.)
                } else {
                    color
                })
        }
        self.row += 1;
        Ok(())
    }
    fn finish(self) -> io::Result<Photo> {
        if self.row != self.img.h {
            return Err(invalid());
        }
        Ok(self.img)
    }
    fn all(mut self, bytes: &[u8], ch: usize) -> io::Result<Photo> {
        for (y, row) in bytes.chunks(self.w * ch).enumerate() {
            self.line(y, row, ch)?
        }
        self.finish()
    }
}
pub fn decode(data: &[u8], size: usize) -> io::Result<Photo> {
    if data.starts_with(b"\xff\xd8") {
        use jpeg_decoder::{Decoder, PixelFormat};
        let mut d = Decoder::new(data);
        d.set_max_decoding_buffer_size(32 << 20);
        d.read_info().map_err(|_| invalid())?;
        let info = d.info().ok_or_else(invalid)?;
        dimensions(info.width as usize, info.height as usize)?;
        let channels = match info.pixel_format {
            PixelFormat::L8 => 1,
            PixelFormat::RGB24 => 3,
            _ => return Err(invalid()),
        };
        let (w, h) = d.scale(size as u16, size as u16).map_err(|_| invalid())?;
        return Resize::new(w as usize, h as usize, size)?
            .all(&d.decode().map_err(|_| invalid())?, channels);
    }
    if data.starts_with(b"\x89PNG") {
        let mut d = png::Decoder::new(Cursor::new(data));
        d.set_limits(png::Limits { bytes: 24 << 20 });
        d.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut r = d.read_info().map_err(|_| invalid())?;
        let mut out = Resize::new(r.info().width as usize, r.info().height as usize, size)?;
        let channels = r.output_color_type().0.samples();
        if r.info().interlaced {
            let n = r
                .output_buffer_size()
                .filter(|n| *n < 24 << 20)
                .ok_or_else(invalid)?;
            let mut buf = vec![0; n];
            r.next_frame(&mut buf).map_err(|_| invalid())?;
            return out.all(&buf, channels);
        }
        let mut y = 0;
        while let Some(row) = r.next_row().map_err(|_| invalid())? {
            out.line(y, row.data(), channels)?;
            y += 1;
        }
        return out.finish();
    }
    if data.starts_with(b"GIF8") {
        let mut opts = gif::DecodeOptions::new();
        opts.set_color_output(gif::ColorOutput::RGBA);
        opts.set_memory_limit(gif::MemoryLimit::Bytes(
            std::num::NonZeroU64::new(24 << 20).unwrap(),
        ));
        let mut reader = opts.read_info(data).map_err(|_| invalid())?;
        let frame = reader
            .read_next_frame()
            .map_err(|_| invalid())?
            .ok_or_else(invalid)?;
        return Resize::new(frame.width as usize, frame.height as usize, size)?
            .all(&frame.buffer, 4);
    }
    if data.starts_with(b"RIFF") {
        let mut r = image_webp::WebPDecoder::new(Cursor::new(data)).map_err(|_| invalid())?;
        r.set_memory_limit(32 << 20);
        let (w, h) = r.dimensions();
        let out = Resize::new(w as usize, h as usize, size)?;
        let ch = if r.has_alpha() { 4 } else { 3 };
        let mut buf = vec![
            0;
            r.output_buffer_size()
                .filter(|n| *n < 32 << 20)
                .ok_or_else(invalid)?
        ];
        r.read_image(&mut buf).map_err(|_| invalid())?;
        return out.all(&buf, ch);
    }
    Err(invalid())
}

type Key = (String, usize);
type Picture = (Key, Option<Arc<Photo>>);
/// Only visible items schedule work. Out-of-view jobs disappear on the next draw.
pub struct Images {
    cache: VecDeque<Picture>,
    pending: HashSet<Key>,
    wanted: Vec<Key>,
    tx: mpsc::SyncSender<(u64, Key)>,
    rx: mpsc::Receiver<(u64, Picture)>,
    generation: u64,
}
fn fetch(url: &str, size: usize) -> Option<Photo> {
    if !media_url(url) {
        return None;
    }
    let response = Https
        .send(Request::get(
            url,
            if size > 720 { 5 << 20 } else { 2 << 20 },
        ))
        .ok()?;
    if !response.ok() {
        return None;
    }
    decode(&response.body, size).ok()
}
impl Default for Images {
    fn default() -> Self {
        let (tx, work) = mpsc::sync_channel::<(u64, Key)>(1);
        let (send, rx) = mpsc::sync_channel(2);
        let _ = std::thread::Builder::new()
            .name("media".into())
            .stack_size(1024 * 1024)
            .spawn(move || {
                while let Ok((generation, (url, size))) = work.recv() {
                    let im = fetch(&url, size).map(Arc::new);
                    if send.send((generation, ((url, size), im))).is_err() {
                        break;
                    }
                }
            });
        Self {
            cache: VecDeque::new(),
            pending: HashSet::new(),
            wanted: vec![],
            tx,
            rx,
            generation: 0,
        }
    }
}
impl Images {
    pub fn begin(&mut self) {
        self.wanted.clear()
    }
    pub fn get(&mut self, url: &str, width: usize) -> Option<Arc<Photo>> {
        if url.is_empty() {
            return None;
        }
        let key = (url.to_string(), width);
        if let Some(idx) = self.cache.iter().position(|(k, _)| k == &key) {
            let row = self.cache.remove(idx)?;
            let im = row.1.clone();
            self.cache.push_front(row);
            return im;
        }
        if !self.pending.contains(&key) && !self.wanted.contains(&key) && self.wanted.len() < 24 {
            self.wanted.push(key)
        }
        None
    }
    pub fn seed(&mut self, url: &str, width: usize, photo: Photo) {
        let key = (url.to_owned(), width);
        self.cache.retain(|(old, _)| old != &key);
        self.cache.push_front((key, Some(Arc::new(photo))));
        self.trim(12 << 20);
    }
    pub fn run(&mut self) {
        for key in self.wanted.drain(..) {
            if self.pending.len() >= 2 || self.tx.try_send((self.generation, key.clone())).is_err()
            {
                break;
            }
            self.pending.insert(key);
        }
    }
    pub fn busy(&self) -> bool {
        !self.pending.is_empty()
    }
    pub fn poll(&mut self) -> bool {
        let mut done = false;
        while let Ok((generation, (key, im))) = self.rx.try_recv() {
            // A late result from a previous account must not consume a new
            // request for the same URL after a lock or memory warning.
            if generation == self.generation && self.pending.remove(&key) {
                self.cache.retain(|(old, _)| old != &key);
                self.cache.push_front((key, im));
                done = true;
            }
        }
        if done {
            self.trim(14 << 20)
        }
        done
    }
    pub fn trim(&mut self, limit: usize) {
        if limit == 0 {
            self.generation = self.generation.wrapping_add(1);
            self.pending.clear();
            self.wanted.clear();
            self.cache.clear();
            return;
        }
        let mut used = 0;
        self.cache.truncate(96);
        self.cache.retain(|(_, p)| {
            let bytes = p.as_ref().map_or(0, |p| p.px.len() * 4);
            if used + bytes > limit {
                return false;
            }
            used += bytes;
            true
        })
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;
    #[test]
    fn stale_completion_cannot_replace_a_new_request_for_the_same_image() {
        let (send, rx) = mpsc::sync_channel(2);
        let mut images = Images {
            rx,
            ..Images::default()
        };
        let key = ("cover".to_owned(), 90);
        images.pending.insert(key.clone());
        images.trim(0);
        images.pending.insert(key.clone());
        send.send((0, (key.clone(), None))).unwrap();
        assert!(!images.poll());
        assert!(images.pending.contains(&key));
        send.send((1, (key, Some(Arc::new(Photo::default())))))
            .unwrap();
        assert!(images.poll());
        assert!(!images.busy());
        images.seed("cover", 90, Photo::default());
        assert_eq!(images.cache.len(), 1);
        images.trim(0);
        assert!(images.cache.is_empty());
    }
}
