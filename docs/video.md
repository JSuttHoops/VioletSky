# Video in VioletSky

Videos play **inside the post** by default. When you stop scrolling for about a third of a second, VioletSky starts one visible clip near the center of the screen. Each video starts muted.

- Tap the video to pause, resume or replay it. Tap the speaker for sound if the video includes an audio track.
- Drag the thin line at the bottom to seek. A vertical swipe still scrolls the feed.
- Tap the top-right arrows to expand. You can skip forward or back 10 seconds there. Close the expanded view to keep watching at the same position in the post.
- Scroll away or leave the app to stop the stream.

**Settings → Autoplay videos** is on by default. Turn it off to see previews until you press play. **Data saver** requests smaller streams where available. Both modes can use mobile data.

## Playback

VioletSky chooses one H.264 stream from Bluesky’s HLS playlist. It aims for a 480-pixel short edge, or 240 pixels with Data saver. The selected streams can contain MPEG-TS or fragmented MP4 segments, with or without mono or stereo AAC-LC audio.

The app’s HTTPS client fetches the current segment and at most one ahead. The [Rust player](../src/video/codec.rs) reads the local bytes, decodes pictures in dependency order and uses their timestamps to display them in order. Seeking discards stale work. Audio goes to VioletOS as 48 kHz stereo PCM. VioletSky never writes video to disk.

The playlist limit is 15 minutes and 512 segments. A segment can be up to 6 MiB and 30 seconds long. The player selects streams up to 983,040 pixels per frame. It supports progressive 8-bit H.264 with 4:2:0 chroma. Unsupported codecs, encrypted streams, live playlists and byte-range media can’t play. Video uploads and captions are still on the roadmap. **ALT** shows the author’s description.

## Verify playback

Run these commands in a prepared emulator workspace with FFmpeg and libx264 on the host. FFmpeg generates the test patterns. It does not ship in the v0.1.2 app.

```powershell
python tools/build.py --fixtures
python tools/dev.py test --lib --all-features -- --include-ignored
python tools/playback.py
```

The offline tests use a white strip and a short noise pulse at the same point each second. They check silent autoplay, sound after unmuting, silence through pause and seek, and synchronization after resuming. The script reads the virtual speaker and screen on a temporary disk.

For a public check, build and install with `--preview`, choose **Test public feeds** and open [Bluesky’s silent demo](https://bsky.app/profile/bsky.app/post/3n4dlnvtgi22g) through Search. Pause inline, expand the player, resume, then close it. Playback should continue in the post.

## Emulator results

The v0.1.2 Preview build streamed the public demo on the Windows ARM64 emulator. The clip paused inline, resumed in the expanded player and continued in the feed. No account was required for this test.

Each row below covers six matched flashes and pulses in one offline run with the new decoder. The test used 320 × 180 clips at 20 frames per second on a disposable VioletOS `d7a09d8ff56c` guest.

| Playback | Median absolute offset | Largest observed offset |
| --- | ---: | ---: |
| MPEG-TS in a post | 30.5 ms | 49 ms |
| Fragmented MP4 in the expanded player | 65.5 ms | 109 ms |

Handset playback, Bluetooth latency and battery use still need testing.

## Decoder sources

The Store Docker build uses [rust_h264](https://crates.io/crates/rust_h264/0.6.1) and [Symphonia](https://crates.io/crates/symphonia-codec-aac/0.5.5). The release asset `VioletSky-notices.zip` contains the unmodified Symphonia source packages in `sources/`. Their checksums match [Cargo.lock](../Cargo.lock) and their files remain under [MPL 2.0](../licenses/MPL-2.0.txt).

For earlier FFmpeg-based releases, use the [v0.1.1 build and relinking instructions](https://github.com/JSuttHoops/VioletSky/blob/v0.1.1/docs/video.md#ffmpeg-source-and-relinking).
