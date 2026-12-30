//! Parse one bounded HLS segment. The H.264 decoder consumes samples in
//! decoding order. The player receives video and PCM in presentation order.
mod iso;
mod picture;
mod sound;
mod ts;

use super::playlist::{FORMAT, MAX_INIT, MAX_SEGMENT};
use crate::{http::Result, image::Photo};
use picture::{Picture, Video};
use sound::{AudioFormat, Sound};
use std::{collections::BTreeMap, iter::Enumerate, vec::IntoIter};

const MAX_PACKETS: usize = 6000;
const MAX_REORDER: usize = 8;

struct Packet {
    pts: i64,
    bytes: Vec<u8>,
}
impl Packet {
    fn new(pts: i64, bytes: &[u8]) -> Result<Self> {
        if bytes.is_empty() || bytes.len() > 2 << 20 || pts.unsigned_abs() > 120_000_000 {
            return Err(FORMAT);
        }
        Ok(Self {
            pts,
            bytes: bytes.to_vec(),
        })
    }
}

#[derive(Default)]
struct Tracks {
    avcc: Option<Vec<u8>>,
    audio: Vec<Packet>,
    video: Vec<Packet>,
    format: Option<AudioFormat>,
    bytes: usize,
}
impl Tracks {
    fn reserve(&mut self, packet: &Packet) -> Result<()> {
        // Repeated offsets in a fragment must not amplify a small input.
        self.bytes += packet.bytes.len();
        if self.bytes > MAX_SEGMENT || self.video.len() + self.audio.len() >= MAX_PACKETS {
            return Err(FORMAT);
        }
        Ok(())
    }

    fn push_video(&mut self, packet: Packet) -> Result<()> {
        self.reserve(&packet)?;
        if self.video.len() >= 1800 {
            return Err(FORMAT);
        }
        self.video.push(packet);
        Ok(())
    }

    fn push_audio(&mut self, format: AudioFormat, packet: Packet) -> Result<()> {
        self.reserve(&packet)?;
        if packet.bytes.len() > 8192 || self.format.is_some_and(|f| f != format) {
            return Err(FORMAT);
        }
        self.format = Some(format);
        self.audio.push(packet);
        Ok(())
    }
}

pub(super) enum Data<'a> {
    Video(Photo),
    Audio(&'a [u8]),
    Skipped,
}

pub(super) struct Decoder {
    video: Video,
    sound: Option<Sound>,
    audio: IntoIter<Packet>,
    coded: Enumerate<IntoIter<Packet>>,
    display: IntoIter<(i64, usize)>,
    pending: BTreeMap<usize, Picture>,
}

impl Decoder {
    pub fn open(src: Vec<u8>) -> Result<Self> {
        if src.is_empty() || src.len() > MAX_SEGMENT + MAX_INIT {
            return Err(FORMAT);
        }
        let mut tracks = if src[0] == 0x47 {
            ts::read(&src)?
        } else {
            iso::read(&src)?
        };
        drop(src);
        if tracks.video.is_empty() {
            return Err(FORMAT);
        }
        tracks.audio.sort_by_key(|p| p.pts);
        let mut display: Vec<_> = tracks
            .video
            .iter()
            .enumerate()
            .map(|(i, p)| (p.pts, i))
            .collect();
        display.sort_unstable();
        let (first, last) = (display[0].0, display[display.len() - 1].0);
        if last - first > 35000
            || tracks
                .audio
                .iter()
                .any(|p| p.pts < first - 35000 || p.pts > first + 35000)
        {
            return Err(FORMAT);
        }
        Ok(Self {
            video: Video::new(tracks.avcc.as_deref())?,
            sound: tracks.format.map(Sound::new).transpose()?,
            audio: tracks.audio.into_iter(),
            coded: tracks.video.into_iter().enumerate(),
            display: display.into_iter(),
            pending: BTreeMap::new(),
        })
    }

    pub fn has_audio(&self) -> bool {
        self.sound.is_some()
    }

    fn picture(&mut self, index: usize) -> Result<Picture> {
        if let Some(frame) = self.pending.remove(&index) {
            return Ok(frame);
        }
        for (i, packet) in &mut self.coded {
            let frame = self.video.decode(&packet.bytes)?;
            if i == index {
                return Ok(frame);
            }
            if self.pending.len() >= MAX_REORDER {
                return Err(FORMAT);
            }
            self.pending.insert(i, frame);
        }
        Err(FORMAT)
    }

    pub fn next(&mut self, skip: bool) -> Result<Option<(i64, Data<'_>)>> {
        let time = self.display.as_slice().first().map_or(i64::MAX, |p| p.0);
        if self.audio.as_slice().first().is_some_and(|p| p.pts <= time) {
            let packet = self.audio.next().ok_or(FORMAT)?;
            let pts = packet.pts;
            let pcm = self.sound.as_mut().ok_or(FORMAT)?.decode(packet)?;
            return Ok(Some((pts, Data::Audio(pcm))));
        }
        let Some((pts, index)) = self.display.next() else {
            return Ok(None);
        };
        // A late frame may still be a reference for subsequent pictures.
        let frame = self.picture(index)?;
        Ok(Some((
            pts,
            if skip {
                Data::Skipped
            } else {
                Data::Video(frame.photo()?)
            },
        )))
    }
}

#[cfg(test)]
mod tests;
