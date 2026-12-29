//! The HLS transport-stream subset used by the player. Gather elementary
//! streams by PID, discard padding, then split ADTS frames within each PES.
//! No parser here follows URLs or allocates from a declared packet length.
use super::{AudioFormat, Packet, Tracks, FORMAT};
use crate::http::Result;

const TS: usize = 188;
const TICKS: i64 = 1 << 33;

#[derive(Default)]
struct Stream {
    pid: Option<u16>,
    counter: Option<u8>,
    data: Vec<u8>,
}
impl Stream {
    fn finish(&mut self, result: &mut Tracks, video: bool, base: &mut Option<i64>) -> Result<()> {
        if self.data.is_empty() {
            return Ok(());
        }
        let pes = std::mem::take(&mut self.data);
        if pes.len() < 14 || pes[7] & 0x80 == 0 || pes[8] < 5 {
            return Err(FORMAT);
        }
        let length = u16::from_be_bytes([pes[4], pes[5]]) as usize;
        let last = if length == 0 { pes.len() } else { length + 6 };
        let payload = pes.get(9 + pes[8] as usize..last).ok_or(FORMAT)?;
        let pts = timestamp(&pes[9..14])?;
        let anchor = *base.get_or_insert(pts);
        // Keep the real clock across segments, but unwrap a 33-bit rollover
        // within one segment before converting to milliseconds.
        let delta = (pts - anchor + TICKS / 2).rem_euclid(TICKS) - TICKS / 2;
        if delta.abs() > 35 * 90_000 {
            return Err(FORMAT);
        }
        let pts = anchor + delta;
        if video {
            result.push_video(Packet::new((pts + 45) / 90, payload)?)?;
        } else {
            adts(payload, pts, result)?;
        }
        Ok(())
    }
}

fn timestamp(p: &[u8]) -> Result<i64> {
    if p[0] & 1 == 0 || p[2] & 1 == 0 || p[4] & 1 == 0 {
        return Err(FORMAT);
    }
    Ok(((p[0] as i64 & 14) << 29)
        | ((p[1] as i64) << 22)
        | ((p[2] as i64 & 254) << 14)
        | ((p[3] as i64) << 7)
        | (p[4] as i64 >> 1))
}

fn adts(mut buf: &[u8], pts: i64, tracks: &mut Tracks) -> Result<()> {
    let mut samples = 0;
    while !buf.is_empty() {
        if buf.len() < 7 || buf[0] != 0xff || buf[1] & 0xf6 != 0xf0 || buf[6] & 3 != 0 {
            return Err(FORMAT);
        }
        let header = if buf[1] & 1 != 0 { 7 } else { 9 };
        let frame =
            ((buf[3] as usize & 3) << 11) | ((buf[4] as usize) << 3) | ((buf[5] as usize) >> 5);
        let fmt = AudioFormat::parse(
            (buf[2] >> 6) + 1,
            (buf[2] >> 2) & 15,
            ((buf[2] & 1) << 2) | (buf[3] >> 6),
        )?;
        let time = (pts + 45) / 90 + (samples * 1000 + fmt.rate as i64 / 2) / fmt.rate as i64;
        let body = buf.get(header..frame).ok_or(FORMAT)?;
        tracks.push_audio(fmt, Packet::new(time, body)?)?;
        samples += 1024;
        buf = &buf[frame..];
    }
    Ok(())
}

// Bluesky streams contain one AVC track and optionally one AAC track.
// Accept only those PES stream ids, skipping PSI, ID3 and null packets.
pub(super) fn read(bytes: &[u8]) -> Result<Tracks> {
    let (blocks, tail) = bytes.as_chunks::<TS>();
    if !tail.is_empty() {
        return Err(FORMAT);
    }
    let mut tracks = Tracks::default();
    let (mut video, mut audio) = (Stream::default(), Stream::default());
    let mut anchor = None;
    for p in blocks {
        if p[0] != 0x47 || p[1] & 0x80 != 0 || p[3] & 0xc0 != 0 {
            return Err(FORMAT);
        }
        let pid = (u16::from(p[1] & 31) << 8) | u16::from(p[2]);
        if pid == 0 || pid == 8191 || p[3] & 16 == 0 {
            continue;
        }
        let start = p[1] & 64 != 0;
        let offset = if p[3] & 32 != 0 { 5 + p[4] as usize } else { 4 };
        let data = p.get(offset..).ok_or(FORMAT)?;
        if start && data.starts_with(&[0, 0, 1]) {
            match data.get(3) {
                Some(0xe0..=0xef) if video.pid.is_none() => video.pid = Some(pid),
                Some(0xc0..=0xdf) if audio.pid.is_none() => audio.pid = Some(pid),
                _ => {}
            }
        }
        let picture = video.pid == Some(pid);
        let stream = if picture {
            &mut video
        } else if audio.pid == Some(pid) {
            &mut audio
        } else {
            continue;
        };
        let count = p[3] & 15;
        if let Some(prev) = stream.counter {
            if count == prev {
                continue;
            }
            if count != (prev + 1) & 15 {
                return Err(FORMAT);
            }
        }
        stream.counter = Some(count);
        if start {
            if !data.starts_with(&[0, 0, 1]) {
                return Err(FORMAT);
            }
            stream.finish(&mut tracks, picture, &mut anchor)?;
        }
        stream.data.extend_from_slice(data);
    }
    video.finish(&mut tracks, true, &mut anchor)?;
    audio.finish(&mut tracks, false, &mut anchor)?;
    Ok(tracks)
}
