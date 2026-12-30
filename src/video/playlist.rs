//! Bluesky's HLS profile: H.264/AAC VOD with MPEG-TS or fMP4 segments.
//! Fetch only the selected quality. The decoder never opens a URL.
use crate::http::{checked_url, Error, Request, Result, Transport};
use url::Url;

pub const FORMAT: Error = Error("This video format isn’t supported.");
const SIZE: Error = Error("This video is too large for the player.");
const MAX_PLAYLIST: usize = 256 << 10;
pub const MAX_SEGMENT: usize = 6 << 20;
pub(super) const MAX_INIT: usize = 512 << 10;

pub struct Movie {
    pub segments: Vec<Segment>,
    pub init: Vec<u8>,
    pub duration: u64,
}
pub struct Segment {
    pub url: String,
    pub start: u64,
    pub end: u64,
}

fn source(value: &str) -> Result<Url> {
    let url = checked_url(value).map_err(|_| FORMAT)?;
    if !crate::http::video_host(&url) {
        return Err(FORMAT);
    }
    Ok(url)
}
fn relative(base: &Url, path: &str) -> Result<String> {
    if path.is_empty() || path.len() > 4096 || path.contains('\\') {
        return Err(FORMAT);
    }
    Ok(source(base.join(path).map_err(|_| FORMAT)?.as_str())?.into())
}
pub fn fetch(t: &dyn Transport, url: &str, limit: usize) -> Result<Vec<u8>> {
    source(url)?;
    let reply = t.send(Request::get(url, limit))?;
    if reply.status != 200 || reply.body.is_empty() {
        return Err(Error("Couldn’t load the video."));
    }
    if reply.body.len() > limit {
        return Err(SIZE);
    }
    Ok(reply.body)
}
fn playlist(t: &dyn Transport, url: &Url) -> Result<String> {
    let text = String::from_utf8(fetch(t, url.as_str(), MAX_PLAYLIST)?).map_err(|_| FORMAT)?;
    if text.lines().next().map(str::trim) != Some("#EXTM3U") {
        return Err(FORMAT);
    }
    Ok(text)
}
fn attr<'a>(mut line: &'a str, field: &str) -> Option<&'a str> {
    while let Some((key, rest)) = line.split_once('=') {
        let (value, tail) = if let Some(quoted) = rest.strip_prefix('"') {
            let (s, next) = quoted.split_once('"')?;
            (s, next.strip_prefix(',').unwrap_or(""))
        } else {
            rest.split_once(',').unwrap_or((rest, ""))
        };
        if key.trim() == field {
            return Some(value);
        }
        line = tail;
    }
    None
}
fn variant(base: &Url, data: &str, saver: bool) -> Result<Option<String>> {
    let mut master = false;
    let mut candidate = None;
    let mut selected = None;
    let mut best = u64::MAX;
    let target = if saver { 240 } else { 480 };
    for line in data.lines().map(str::trim) {
        if let Some(attrs) = line.strip_prefix("#EXT-X-STREAM-INF:") {
            master = true;
            candidate = None;
            if attr(attrs, "CODECS")
                .is_some_and(|s| !s.split(',').any(|x| x.trim().starts_with("avc1")))
            {
                continue;
            }
            let Some((w, h)) = attr(attrs, "RESOLUTION").and_then(|v| v.split_once('x')) else {
                continue;
            };
            let (Ok(w), Ok(h)) = (w.parse::<u64>(), h.parse::<u64>()) else {
                continue;
            };
            if w.min(h) == 0 || w.max(h) > 2048 || w * h > 983040 {
                continue;
            }
            let bitrate = attr(attrs, "AVERAGE-BANDWIDTH")
                .or_else(|| attr(attrs, "BANDWIDTH"))
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(2_000_000);
            let distance = w.min(h).abs_diff(target);
            candidate = Some(distance * 100_000_000 + bitrate.min(99_999_999));
        } else if !line.is_empty() && !line.starts_with('#') {
            if let Some(score) = candidate.take() {
                if score < best {
                    selected = Some(relative(base, line)?);
                    best = score
                }
            }
        }
    }
    if master && selected.is_none() {
        return Err(FORMAT);
    }
    Ok(selected)
}
fn media(t: &dyn Transport, base: &Url, data: &str) -> Result<Movie> {
    let mut start = 0u64;
    let mut next = None;
    let mut segments = vec![];
    let mut done = false;
    let mut map = None;
    for line in data.lines().map(str::trim) {
        if line == "#EXT-X-ENDLIST" {
            done = true;
            break;
        }
        if let Some(v) = line.strip_prefix("#EXTINF:") {
            if next.is_some() {
                return Err(FORMAT);
            }
            let seconds = v
                .split(',')
                .next()
                .ok_or(FORMAT)?
                .parse::<f64>()
                .map_err(|_| FORMAT)?;
            if !(0.001..=30.).contains(&seconds) {
                return Err(FORMAT);
            }
            next = Some((seconds * 1000.).round() as u64);
        } else if let Some(attrs) = line.strip_prefix("#EXT-X-MAP:") {
            if map.is_some() || !segments.is_empty() || attr(attrs, "BYTERANGE").is_some() {
                return Err(FORMAT);
            }
            map = Some(relative(base, attr(attrs, "URI").ok_or(FORMAT)?)?);
        } else if line.starts_with("#EXT-X-KEY:") || line.starts_with("#EXT-X-BYTERANGE:") {
            return Err(FORMAT);
        } else if !line.is_empty() && !line.starts_with('#') {
            let end = start + next.take().ok_or(FORMAT)?;
            if segments.len() >= 512 || end > 900_000 {
                return Err(SIZE);
            }
            segments.push(Segment {
                url: relative(base, line)?,
                start,
                end,
            });
            start = end;
        }
    }
    if !done || segments.is_empty() || next.is_some() {
        return Err(FORMAT);
    }
    let init = if let Some(url) = map {
        fetch(t, &url, MAX_INIT)?
    } else {
        vec![]
    };
    Ok(Movie {
        segments,
        init,
        duration: start,
    })
}
pub fn open(t: &dyn Transport, url: &str, saver: bool) -> Result<Movie> {
    let base = source(url)?;
    let text = playlist(t, &base)?;
    if let Some(url) = variant(&base, &text, saver)? {
        let selected = source(&url)?;
        let text = playlist(t, &selected)?;
        media(t, &selected, &text)
    } else {
        media(t, &base, &text)
    }
}
impl Movie {
    pub fn seek_index(&self, time: u64) -> usize {
        let i = self
            .segments
            .partition_point(|s| s.end <= time)
            .min(self.segments.len() - 1);
        let segment = &self.segments[i];
        // A slider tap can land just shy of the next keyframe. Don't
        // refetch and decode a full segment for the last ~one frame.
        if time > segment.start && i + 1 < self.segments.len() && segment.end - time <= 32 {
            i + 1
        } else {
            i
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::{Reply, INVALID};
    const URL: &str = "https://video.bsky.app/watch/demo/playlist.m3u8";
    const MASTER:&str="#EXTM3U\n#EXT-X-STREAM-INF:CODECS=\"avc1.4d4,mp4a.40.2\",RESOLUTION=360x540\n360p/video.m3u8\n#EXT-X-STREAM-INF:RESOLUTION=480x720\n480p/video.m3u8\n#EXT-X-STREAM-INF:RESOLUTION=720x1080\n720p/video.m3u8";
    const TS: &str =
        "#EXTM3U\n#EXTINF:6.000,\nvideo0.ts\n#EXTINF:1.150,\nvideo1.ts\n#EXT-X-ENDLIST\n";
    struct Files;
    impl Transport for Files {
        fn send(&self, r: Request<'_>) -> Result<Reply> {
            assert!(r.headers.is_empty() && r.payload.is_none());
            let data = match r.url {
                URL => MASTER,
                "https://video.bsky.app/watch/demo/480p/video.m3u8"
                | "https://video.bsky.app/watch/demo/360p/video.m3u8" => TS,
                "https://video.bsky.app/watch/demo/init.mp4" => "init",
                _ => return Err(INVALID),
            };
            Ok(Reply {
                status: 200,
                body: data.as_bytes().to_vec(),
                nonce: None,
            })
        }
    }
    #[test]
    fn chooses_one_variant_and_locates_precise_seek_points() {
        assert_eq!(fetch(&Files, URL, MAX_SEGMENT).unwrap(), MASTER.as_bytes());
        assert_eq!(fetch(&Files, URL, 1).unwrap_err(), SIZE);
        let movie = open(&Files, URL, false).unwrap();
        assert_eq!(movie.duration, 7150);
        assert_eq!(movie.segments[1].start, 6000);
        assert!(movie.segments[0].url.ends_with("480p/video0.ts"));
        assert_eq!(movie.seek_index(0), 0);
        assert_eq!(movie.seek_index(5967), 0);
        assert_eq!(movie.seek_index(5999), 1);
        assert_eq!(movie.seek_index(6000), 1);
        assert_eq!(movie.seek_index(9000), 1);
        assert!(open(&Files, URL, true).unwrap().segments[1]
            .url
            .ends_with("360p/video1.ts"));
    }
    #[test]
    fn supports_fmp4_and_rejects_unbounded_or_foreign_playlists() {
        let base = source(URL).unwrap();
        let src = TS
            .replace("#EXTM3U", "#EXTM3U\n#EXT-X-MAP:URI=\"init.mp4\"")
            .replace(".ts", ".m4s");
        assert_eq!(media(&Files, &base, &src).unwrap().init, b"init");
        for bad in [
            TS.replace("video0.ts", "https://example.com/other"),
            TS.replace("video1.ts", "//127.0.0.1/a"),
            TS.replace("#EXT-X-ENDLIST", ""),
            TS.replace("6.000", "NaN"),
            TS.replace("6.000", "9999"),
            TS.replace("#EXTM3U", "#EXTM3U\n#EXT-X-KEY:METHOD=AES-128"),
        ] {
            assert!(media(&Files, &base, &bad).is_err())
        }
        assert!(open(
            &Files,
            "http://video.bsky.app/watch/demo/playlist.m3u8",
            false
        )
        .is_err());
        assert!(variant(
            &base,
            &MASTER
                .replace("360x540", "3000x3000")
                .replace("480x720", "3000x3000")
                .replace("720x1080", "3000x3000"),
            false
        )
        .is_err())
    }
}
