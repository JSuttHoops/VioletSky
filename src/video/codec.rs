//! The only unsafe video code. Every decoder and its borrowed input live on one
//! worker. libavformat gets a read-only, bounded cursor with no URL protocols.
use super::playlist::FORMAT;
use crate::{http::Result, image::Photo};
use std::{
    ffi::{c_int, c_void},
    ptr::NonNull,
    sync::Once,
};

type ReadFn = unsafe extern "C" fn(*mut c_void, *mut u8, c_int) -> c_int;
type SeekFn = unsafe extern "C" fn(*mut c_void, i64, c_int) -> i64;

#[link(name = "ffshim", kind = "static")]
#[link(name = "avformat", kind = "static")]
#[link(name = "avcodec", kind = "static")]
#[link(name = "swresample", kind = "static")]
#[link(name = "avutil", kind = "static")]
extern "C" {
    fn ff_init_once();
    fn ff_open_stream(
        input: *mut c_void,
        read: ReadFn,
        seek: SeekFn,
        w: c_int,
        h: c_int,
        threads: c_int,
    ) -> *mut c_void;
    fn ff_next_ex(
        ctx: *mut c_void,
        data: *mut *const u8,
        len: *mut c_int,
        w: *mut c_int,
        h: *mut c_int,
        pts: *mut i64,
        skip_video: c_int,
        audio_only: c_int,
    ) -> c_int;
    fn sky_has_audio(ctx: *const c_void) -> c_int;
    fn ff_close(ctx: *mut c_void);
}

struct Bytes {
    src: Vec<u8>,
    at: usize,
}
unsafe extern "C" fn read(raw: *mut c_void, dest: *mut u8, len: c_int) -> c_int {
    if raw.is_null() || dest.is_null() || len <= 0 {
        return -22;
    }
    // SAFETY: ff_open_stream receives the stable boxed cursor and serializes callbacks.
    let file = unsafe { &mut *raw.cast::<Bytes>() };
    let n = (len as usize).min(file.src.len().saturating_sub(file.at));
    if n == 0 {
        return -541478725;
    } // AVERROR_EOF
      // SAFETY: libavformat supplies at least len writable bytes distinct from the input.
    unsafe { std::ptr::copy_nonoverlapping(file.src.as_ptr().add(file.at), dest, n) };
    file.at += n;
    n as i32
}
unsafe extern "C" fn seek(raw: *mut c_void, delta: i64, kind: c_int) -> i64 {
    if raw.is_null() {
        return -22;
    }
    // SAFETY: same pointer and lifetime guarantee as read.
    let file = unsafe { &mut *raw.cast::<Bytes>() };
    let size = file.src.len() as i64;
    if kind & 0x10000 != 0 {
        return size;
    } // AVSEEK_SIZE
    let start = match kind & !0x20000 {
        0 => 0,
        1 => file.at as i64,
        2 => size,
        _ => return -22,
    };
    let Some(p) = start.checked_add(delta).filter(|v| *v >= 0 && *v <= size) else {
        return -22;
    };
    file.at = p as usize;
    p
}
pub enum Data<'a> {
    Video(Photo),
    Audio(&'a [u8]),
    Skipped,
}
pub struct Decoder {
    ctx: NonNull<c_void>,
    _bytes: Box<Bytes>,
}
// SAFETY: no Rust reference is transferred independently of the owning
// Decoder. The initialized AV contexts are single-threaded and receive only
// the boxed cursor as opaque data. Moving ownership to playback is allowed,
// sharing or concurrently operating a decoder is not.
unsafe impl Send for Decoder {}
impl Decoder {
    pub fn open(src: Vec<u8>) -> Result<Self> {
        static INIT: Once = Once::new();
        INIT.call_once(|| unsafe { ff_init_once() });
        let mut bytes = Box::new(Bytes { src, at: 0 });
        // SAFETY: the box stays allocated through ff_close. A single decoder thread
        // and caps on input, dimensions, stream count and PCM bound the work.
        let ctx =
            unsafe { ff_open_stream((&mut *bytes as *mut Bytes).cast(), read, seek, 720, 1080, 1) };
        // sky_collect has taken owned AVPacket references for the complete segment.
        // Keep the callback target valid but release the original compressed buffer.
        bytes.src = Vec::new();
        bytes.at = 0;
        Ok(Self {
            ctx: NonNull::new(ctx).ok_or(FORMAT)?,
            _bytes: bytes,
        })
    }
    pub fn has_audio(&self) -> bool {
        // SAFETY: the read-only query does not retain the unique decoder.
        unsafe { sky_has_audio(self.ctx.as_ptr()) != 0 }
    }
    pub fn next(&mut self, skip: bool) -> Result<Option<(i64, Data<'_>)>> {
        let mut ptr = std::ptr::null();
        let (mut len, mut w, mut h, mut pts) = (0, 0, 0, 0);
        // SAFETY: ctx is exclusively owned and all out-pointers are valid for the call.
        let ret = unsafe {
            ff_next_ex(
                self.ctx.as_ptr(),
                &mut ptr,
                &mut len,
                &mut w,
                &mut h,
                &mut pts,
                skip as i32,
                0,
            )
        };
        if !(-86_400_000..=120_000_000).contains(&pts) {
            return Err(FORMAT);
        }
        let data = match ret {
            0 => return Ok(None),
            1 if (2..=720).contains(&w)
                && (2..=1080).contains(&h)
                && len == w * h * 4
                && !ptr.is_null()
                && (ptr as usize) % 4 == 0 =>
            {
                // SAFETY: ffshim returns w*h aligned BGRA pixels until the next call.
                let px = unsafe { std::slice::from_raw_parts(ptr.cast::<u32>(), (w * h) as usize) }
                    .to_vec();
                Data::Video(Photo {
                    w: w as usize,
                    h: h as usize,
                    px,
                })
            }
            2 if len > 0 && len <= 65536 && len % 4 == 0 && !ptr.is_null() => {
                // SAFETY: the borrow of self prevents reuse of the PCM buffer.
                Data::Audio(unsafe { std::slice::from_raw_parts(ptr, len as usize) })
            }
            3 => Data::Skipped,
            _ => return Err(FORMAT),
        };
        Ok(Some((pts, data)))
    }
}
impl Drop for Decoder {
    fn drop(&mut self) {
        // SAFETY: the decoder is unique, and _bytes is still alive.
        unsafe { ff_close(self.ctx.as_ptr()) }
    }
}
