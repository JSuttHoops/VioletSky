//! Only compiled into an explicit offline test build. No media is fetched.
use crate::http::{Reply, Request, Result, Transport, INVALID};
pub struct Patterns;
macro_rules! clip {
    ($file:literal) => {
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/build/video-fixture/",
            $file
        ))
    };
}
impl Transport for Patterns {
    fn send(&self, r: Request<'_>) -> Result<Reply> {
        let rest = r
            .url
            .strip_prefix("https://video.bsky.app/test/")
            .ok_or(INVALID)?;
        let sample: &[u8] = match rest {
            "mpegts/index.m3u8" => clip!("mpegts/index.m3u8"),
            "mpegts/0.ts" => clip!("mpegts/0.ts"),
            "mpegts/1.ts" => clip!("mpegts/1.ts"),
            "mpegts/2.ts" => clip!("mpegts/2.ts"),
            "mpegts/3.ts" => clip!("mpegts/3.ts"),
            "fmp4/index.m3u8" => clip!("fmp4/index.m3u8"),
            "fmp4/init.mp4" => clip!("fmp4/init.mp4"),
            "fmp4/0.m4s" => clip!("fmp4/0.m4s"),
            "fmp4/1.m4s" => clip!("fmp4/1.m4s"),
            "fmp4/2.m4s" => clip!("fmp4/2.m4s"),
            "fmp4/3.m4s" => clip!("fmp4/3.m4s"),
            _ => return Err(INVALID),
        };
        Ok(Reply {
            status: 200,
            nonce: None,
            body: sample.to_vec(),
        })
    }
}
