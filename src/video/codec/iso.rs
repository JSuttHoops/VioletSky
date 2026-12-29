//! Read a self-contained HLS initialization section followed by AVC/AAC
//! movie fragments. All sample offsets must point inside a local mdat.
//! Box nesting is fixed. Untrusted sizes never become allocation requests.
use super::{AudioFormat, Packet, Tracks, FORMAT, MAX_PACKETS};
use crate::http::Result;

type Tag = [u8; 4];
struct Cursor<'a>(&'a [u8]);
impl<'a> Cursor<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(n).ok_or(FORMAT)?;
        self.0 = tail;
        Ok(head)
    }
    fn word(&mut self) -> Result<u32> {
        Ok(u32::from_be_bytes(
            self.take(4)?.try_into().map_err(|_| FORMAT)?,
        ))
    }
    fn wide(&mut self) -> Result<u64> {
        Ok(u64::from_be_bytes(
            self.take(8)?.try_into().map_err(|_| FORMAT)?,
        ))
    }
    fn field(&mut self, flags: u32, mask: u32, default: u32) -> Result<u32> {
        if flags & mask == 0 {
            Ok(default)
        } else {
            self.word()
        }
    }
    fn atom(&mut self) -> Result<(Tag, &'a [u8])> {
        let available = self.0.len();
        let size = self.word()?;
        let name = self.take(4)?.try_into().map_err(|_| FORMAT)?;
        let size = match size {
            0 => available,
            1 => usize::try_from(self.wide()?).map_err(|_| FORMAT)?,
            n => n as usize,
        };
        let n = size.checked_sub(available - self.0.len()).ok_or(FORMAT)?;
        Ok((name, self.take(n)?))
    }
    fn descriptor(&mut self, tag: u8) -> Result<Cursor<'a>> {
        if self.take(1)?[0] != tag {
            return Err(FORMAT);
        }
        let mut size = 0;
        for _ in 0..4 {
            let b = self.take(1)?[0];
            size = (size << 7) | usize::from(b & 127);
            if b & 128 == 0 {
                return Ok(Cursor(self.take(size)?));
            }
        }
        Err(FORMAT)
    }
}

fn find<'a>(data: &'a [u8], name: &Tag) -> Result<&'a [u8]> {
    let mut r = Cursor(data);
    while !r.0.is_empty() {
        let (tag, body) = r.atom()?;
        if &tag == name {
            return Ok(body);
        }
    }
    Err(FORMAT)
}
fn number(data: &[u8], offset: usize) -> Result<u32> {
    let mut r = Cursor(data);
    r.take(offset)?;
    r.word()
}
fn id_or_scale(data: &[u8]) -> Result<u32> {
    let val = number(
        data,
        match data.first() {
            Some(0) => 12,
            Some(1) => 20,
            _ => return Err(FORMAT),
        },
    )?;
    if val == 0 {
        return Err(FORMAT);
    }
    Ok(val)
}

fn audio_config(entry: &[u8]) -> Result<AudioFormat> {
    // ES_Descriptor -> DecoderConfigDescriptor -> AudioSpecificConfig.
    let esds = find(entry.get(28..).ok_or(FORMAT)?, b"esds")?;
    let mut root = Cursor(esds);
    root.take(4)?;
    let mut es = root.descriptor(3)?;
    let flags = es.take(3)?[2];
    if flags & 0x80 != 0 {
        es.take(2)?;
    }
    if flags & 0x40 != 0 {
        let len = es.take(1)?[0];
        es.take(len as usize)?;
    }
    if flags & 0x20 != 0 {
        es.take(2)?;
    }
    let mut cfg = es.descriptor(4)?;
    if cfg.take(13)?[0] != 0x40 {
        return Err(FORMAT);
    }
    let config = cfg.descriptor(5)?.take(2)?;
    let bits = u16::from_be_bytes([config[0], config[1]]);
    if bits & 7 != 0 {
        return Err(FORMAT);
    }
    AudioFormat::parse(
        (bits >> 11) as u8,
        ((bits >> 7) & 15) as u8,
        ((bits >> 3) & 15) as u8,
    )
}

#[derive(Clone, Copy)]
struct Track {
    id: u32,
    scale: u32,
    duration: u32,
    size: u32,
    audio: Option<AudioFormat>,
}
fn header(moov: &[u8], tracks: &mut Tracks) -> Result<Vec<Track>> {
    let mut r = Cursor(moov);
    let mut metadata = Vec::new();
    while !r.0.is_empty() {
        let (tag, trak) = r.atom()?;
        if &tag != b"trak" {
            continue;
        }
        let id = id_or_scale(find(trak, b"tkhd")?)?;
        let mdia = find(trak, b"mdia")?;
        let scale = id_or_scale(find(mdia, b"mdhd")?)?;
        let stbl = find(find(mdia, b"minf")?, b"stbl")?;
        let mut list = Cursor(find(stbl, b"stsd")?);
        list.take(4)?;
        if list.word()? != 1 {
            return Err(FORMAT);
        }
        let (coding, entry) = list.atom()?;
        let audio = match &coding {
            b"avc1" | b"avc3" => {
                let avcc = find(entry.get(78..).ok_or(FORMAT)?, b"avcC")?;
                if avcc.len() > 65536 || tracks.avcc.is_some() {
                    return Err(FORMAT);
                }
                tracks.avcc = Some(avcc.to_vec());
                None
            }
            b"mp4a" => Some(audio_config(entry)?),
            _ => return Err(FORMAT),
        };
        if metadata
            .iter()
            .any(|t: &Track| t.id == id || t.audio.is_some() == audio.is_some())
        {
            return Err(FORMAT);
        }
        metadata.push(Track {
            id,
            scale,
            duration: 0,
            size: 0,
            audio,
        });
    }
    let mut extension = Cursor(find(moov, b"mvex")?);
    while !extension.0.is_empty() {
        let (tag, trex) = extension.atom()?;
        if &tag == b"trex" {
            let id = number(trex, 4)?;
            if let Some(t) = metadata.iter_mut().find(|t| t.id == id) {
                t.duration = number(trex, 12)?;
                t.size = number(trex, 16)?;
            }
        }
    }
    Ok(metadata)
}

struct Media<'a> {
    bytes: &'a [u8],
    start: u64,
    base: u64,
}
fn fragment(traf: &[u8], meta: &[Track], media: &Media, tracks: &mut Tracks) -> Result<()> {
    let mut hd = Cursor(find(traf, b"tfhd")?);
    let flags = hd.word()?;
    let id = hd.word()?;
    let info = meta.iter().find(|t| t.id == id).ok_or(FORMAT)?;
    let base = if flags & 1 != 0 {
        hd.wide()?
    } else {
        media.base
    };
    if hd.field(flags, 2, 1)? != 1 {
        return Err(FORMAT);
    }
    let def_dur = hd.field(flags, 8, info.duration)?;
    let def_len = hd.field(flags, 16, info.size)?;
    hd.field(flags, 32, 0)?;
    let mut tfdt = Cursor(find(traf, b"tfdt")?);
    let mut dts = match tfdt.word()? >> 24 {
        0 => u64::from(tfdt.word()?),
        1 => tfdt.wide()?,
        _ => return Err(FORMAT),
    };
    let mut boxes = Cursor(traf);
    let mut pos = None;
    while !boxes.0.is_empty() {
        let (name, body) = boxes.atom()?;
        if &name != b"trun" {
            continue;
        }
        let mut run = Cursor(body);
        let flags = run.word()?;
        let count = run.word()? as usize;
        if flags >> 24 > 1 || count > MAX_PACKETS {
            return Err(FORMAT);
        }
        if flags & 1 != 0 {
            let offset = run.word()? as i32;
            let loc = base.checked_add_signed(i64::from(offset)).ok_or(FORMAT)?;
            pos = Some(
                usize::try_from(loc.checked_sub(media.start).ok_or(FORMAT)?).map_err(|_| FORMAT)?,
            );
        }
        run.field(flags, 4, 0)?;
        for _ in 0..count {
            let duration = run.field(flags, 0x100, def_dur)?;
            let len = run.field(flags, 0x200, def_len)? as usize;
            run.field(flags, 0x400, 0)?;
            let off = run.field(flags, 0x800, 0)?;
            let lead = if flags >> 24 == 1 {
                i64::from(off as i32)
            } else {
                i64::from(off)
            };
            let scale = i128::from(info.scale);
            let pts = ((i128::from(dts) + i128::from(lead)) * 1000 + scale / 2) / scale;
            let at = pos.ok_or(FORMAT)?;
            let end = at.checked_add(len).ok_or(FORMAT)?;
            let packet = Packet::new(
                pts.try_into().map_err(|_| FORMAT)?,
                media.bytes.get(at..end).ok_or(FORMAT)?,
            )?;
            if let Some(fmt) = info.audio {
                tracks.push_audio(fmt, packet)?;
            } else {
                tracks.push_video(packet)?;
            }
            pos = Some(end);
            if duration == 0 {
                return Err(FORMAT);
            }
            dts = dts.checked_add(u64::from(duration)).ok_or(FORMAT)?;
        }
    }
    Ok(())
}

pub(super) fn read(data: &[u8]) -> Result<Tracks> {
    let mut tracks = Tracks::default();
    let meta = header(find(data, b"moov")?, &mut tracks)?;
    if tracks.avcc.is_none() {
        return Err(FORMAT);
    }
    let mut boxes = Cursor(data);
    let mut fragment_info = None;
    while !boxes.0.is_empty() {
        let base = (data.len() - boxes.0.len()) as u64;
        let (name, body) = boxes.atom()?;
        match &name {
            b"moof" => {
                if fragment_info.replace((base, body)).is_some() {
                    return Err(FORMAT);
                }
            }
            b"mdat" => {
                let (base, moof) = fragment_info.take().ok_or(FORMAT)?;
                let start = (data.len() - boxes.0.len() - body.len()) as u64;
                let media = Media {
                    bytes: body,
                    base,
                    start,
                };
                let mut children = Cursor(moof);
                while !children.0.is_empty() {
                    let (tag, traf) = children.atom()?;
                    if &tag == b"traf" {
                        fragment(traf, &meta, &media, &mut tracks)?;
                    }
                }
            }
            _ => {}
        }
    }
    if fragment_info.is_some() {
        return Err(FORMAT);
    }
    Ok(tracks)
}
