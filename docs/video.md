# Video in VioletSky

Videos play **inside the post** by default. When you stop scrolling for about a third of a second, VioletSky starts one visible clip near the center of the screen. Each video starts muted.

- Tap the video to pause, resume or replay it. Tap the speaker for sound if the video includes an audio track.
- Drag the thin line at the bottom to seek. A vertical swipe still scrolls the feed.
- Tap the top-right arrows to expand. You can skip forward or back 10 seconds there. Close the expanded view to keep watching at the same position in the post.
- Scroll away or leave the app to stop the stream.

**Settings → Autoplay videos** is on by default. Turn it off to see previews until you press play. **Data saver** requests smaller streams where available. Both modes can use mobile data.

## Playback

The Rust player reads Bluesky’s HLS playlists and selects one H.264 stream. It supports MPEG-TS and fragmented MP4 with optional AAC. The target short edge is 480 pixels, or 240 with Data saver. Server offerings and the decoder’s pixel limit determine the actual size.

Network requests use the app’s HTTPS client. Only anonymous video reads can follow one redirect to the video CDN. FFmpeg reads a bounded memory buffer. It has no network support. The player streams in short segments. It keeps at most one segment ahead in memory, releases old frames and never writes video to disk. A seek discards stale work. The app writes 48 kHz stereo samples to the VioletOS audio device.

Limits include 6 MiB per segment, 512 segments, 15 minutes and 983,040 pixels per frame. Encrypted, byte-range, live and unsupported codec playlists show an error. Caption tracks and video upload aren’t implemented. The ALT button opens the description supplied by the author.

## Verify playback

1. Build with `python tools/build.py --fixtures` and run `python tools/playback.py`. The offline clips have a white strip and a synchronized pulse in each second. The check verifies silent autoplay in the feed and explicit expansion of a second post. It measures sound after unmuting, pausing, seeking and resuming in both formats on a temporary emulator profile.
2. For a live check, build with `--preview` and install with `python tools/emulator.py --preview`. Choose **Test public feeds** and open [this Bluesky demo](https://bsky.app/profile/bsky.app/post/3n4dlnvtgi22g) through Search. The clip has no audio. Check for motion in the post, pause, expand, close and check that it stays paused. Replay it. Turn off autoplay and confirm that only a tap starts a video.
3. Test sound, interruptions, mobile data use and power consumption on a handset before making performance claims.

## Emulator results

On Windows, the ARM64 production build opened [Bluesky’s silent demo](https://bsky.app/profile/bsky.app/post/3n4dlnvtgi22g) from a signed-in account. The video played in the post, replayed after reaching the end and stayed paused when expanded after a seek. Closing the expanded player kept the position. Startup time varied with buffering and emulator load.

The separate offline test used synthetic clips and the guest’s virtual speaker. Both formats started muted, produced sound when unmuted and stayed quiet while paused and seeking. Each row covers six matched flashes and pulses in one run.

| Test | Median absolute offset | Largest observed offset |
| --- | ---: | ---: |
| MPEG-TS in a post | 45 ms | 61 ms |
| Fragmented MP4 in the expanded player | 49 ms | 82 ms |

These measurements cover the virtual screen and speaker. Handset playback, Bluetooth latency and battery use still need testing.

## FFmpeg source and relinking

The ARM64 app links libavcodec, libavformat, libavutil and libswresample from [FFmpeg 8.1.4](https://ffmpeg.org/releases/ffmpeg-8.1.4.tar.xz) under the [GNU LGPL 2.1 or later](../licenses/FFmpeg-LGPL-2.1.txt). The build leaves FFmpeg’s source unchanged. [tools/media.py](../tools/media.py) verifies the source archive, adapts VioletOS’s C interface and inserts [packet ordering](../tools/packets.h). [tools/media.sh](../tools/media.sh) contains the exact configuration.

Download the matching source code and `ffmpeg-8.1.4.tar.xz` from the same [GitHub release](https://github.com/JSuttHoops/VioletSky/releases). Follow the [build instructions](../README.md#build-and-run-on-windows). To relink with a modified FFmpeg, set `VIOLETSKY_FFMPEG_SOURCE` to the absolute path of your compatible source archive in tar.xz format, with one top-level folder. Run `python tools/build.py`. Unset the variable and rebuild to restore the pinned decoder. Keep the notices, corresponding source and relinking materials with any future distribution.
