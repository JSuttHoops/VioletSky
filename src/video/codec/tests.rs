use super::*;

#[test]
fn rejects_unusable_segments_and_overlapping_sample_budgets() {
    for data in [vec![], vec![0x47; 188], vec![0; 12], vec![255; 255]] {
        assert!(Decoder::open(data).is_err());
    }
    let mut tracks = Tracks::default();
    for _ in 0..3 {
        tracks
            .push_video(Packet::new(0, &vec![0; 2 << 20]).unwrap())
            .unwrap();
    }
    assert!(tracks.push_video(Packet::new(0, &[1]).unwrap()).is_err());
    assert!(Packet::new(i64::MIN, &[1]).is_err());
    assert!(Packet::new(0, &[]).is_err());
}

#[test]
fn accepts_only_supported_consistent_aac() {
    let mono = AudioFormat::parse(2, 4, 1).unwrap();
    assert_eq!(mono.rate, 44100);
    let stereo = AudioFormat::parse(2, 3, 2).unwrap();
    assert_eq!(stereo.rate, 48000);
    assert!(AudioFormat::parse(2, 3, 6).is_err());
    assert!(AudioFormat::parse(2, 15, 1).is_err());
    assert!(AudioFormat::parse(5, 3, 2).is_err());
    let mut tracks = Tracks::default();
    tracks
        .push_audio(mono, Packet::new(0, &[1]).unwrap())
        .unwrap();
    assert!(tracks
        .push_audio(stereo, Packet::new(1, &[1]).unwrap())
        .is_err());
}

fn samples() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("video-fixture")
}

fn segment(mode: &str, n: usize) -> Vec<u8> {
    let path = samples().join(mode);
    let read = |file: String| {
        std::fs::read(path.join(file)).expect("Run python tools/clip.py before the media tests")
    };
    if mode == "mpegts" {
        read(format!("{n}.ts"))
    } else {
        let mut buf = read("init.mp4".into());
        buf.extend(read(format!("{n}.m4s")));
        buf
    }
}

#[test]
#[ignore = "requires the synthetic clips from python tools/clip.py"]
fn plays_both_hls_containers_with_synchronized_audio_and_b_frames() {
    for mode in ["mpegts", "fmp4"] {
        let mut frames = Vec::new();
        let mut flashes = Vec::new();
        let mut pulses = Vec::new();
        let mut total = 0;
        for n in 0..4 {
            let mut decoder = Decoder::open(segment(mode, n)).unwrap();
            assert!(decoder.has_audio());
            let mut last = i64::MIN;
            while let Some((pts, output)) = decoder.next(false).unwrap() {
                assert!(pts >= last, "{mode} {n} PTS {pts} after {last}");
                last = pts;
                match output {
                    Data::Video(photo) => {
                        assert_eq!((photo.w, photo.h), (320, 180));
                        frames.push(pts);
                        if photo.px[7 * 320 + 100] & 255 > 220 {
                            flashes.push(pts);
                        }
                    }
                    Data::Audio(pcm) => {
                        assert_eq!(pcm.len() % 4, 0);
                        total += pcm.len() / 4;
                        if pcm
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .any(|p| i16::from_le_bytes([p[0], p[1]]).unsigned_abs() > 1200)
                        {
                            pulses.push(pts);
                        }
                    }
                    Data::Skipped => panic!("missed a requested picture"),
                }
            }
        }
        assert_eq!(frames.len(), 160);
        assert!(frames.windows(2).all(|p| p[1] - p[0] == 50));
        assert!((383000..=386000).contains(&total), "{mode} {total} samples");
        assert!((16..=24).contains(&flashes.len()), "{mode} {flashes:?}");
        for second in 0..8 {
            let expected = frames[0] + 1000 * second + 400;
            assert!(
                flashes.iter().any(|f| (f - expected).abs() <= 50),
                "{mode} missing flash at {expected}"
            );
            assert!(
                pulses.iter().any(|p| (p - expected).abs() <= 50),
                "{mode} at {expected} {pulses:?}"
            );
        }
    }
}

#[test]
#[ignore = "requires the synthetic clips from python tools/clip.py"]
fn skipping_color_conversion_keeps_reference_frames() {
    let mut decoder = Decoder::open(segment("fmp4", 0)).unwrap();
    let mut count = 0;
    while let Some((_, item)) = decoder.next(count < 9).unwrap() {
        match item {
            Data::Skipped => count += 1,
            Data::Video(photo) => {
                assert_eq!(count, 9);
                assert!(photo.px[4] & 255 > 220);
                return;
            }
            _ => {}
        }
    }
    panic!("No frame after a skip")
}

#[test]
#[ignore = "requires the synthetic clips from python tools/clip.py"]
fn silent_and_mono_portrait_streams_keep_size_and_duration() {
    for (name, has_audio) in [("mono", true), ("silent", false)] {
        let src = std::fs::read(samples().join(format!("{name}.ts"))).unwrap();
        let mut decoder = Decoder::open(src).unwrap();
        assert_eq!(decoder.has_audio(), has_audio);
        let mut frames = 0;
        let mut total = 0;
        let mut blocks = 0;
        while let Some((_, data)) = decoder.next(false).unwrap() {
            match data {
                Data::Video(photo) => {
                    assert_eq!((photo.w, photo.h), (240, 426));
                    frames += 1;
                }
                Data::Audio(pcm) => {
                    let (stereo, tail) = pcm.as_chunks::<4>();
                    assert!(tail.is_empty());
                    assert!(stereo.iter().all(|x| x[..2] == x[2..]));
                    total += stereo.len();
                    blocks += 1;
                }
                Data::Skipped => panic!("unexpected skip"),
            }
        }
        assert_eq!(frames, 30);
        assert_eq!(blocks > 0, has_audio);
        assert_eq!(total, (blocks * 1024_usize * 48000).div_ceil(44100));
    }
}

#[test]
#[ignore = "requires the synthetic clips from python tools/clip.py"]
fn rejects_truncated_media_and_invalid_transport_sequences() {
    let mut stream = segment("mpegts", 0);
    stream.pop();
    assert!(Decoder::open(stream).is_err());
    let mut mp4 = segment("fmp4", 0);
    mp4.pop();
    assert!(Decoder::open(mp4).is_err());
    let mut stream = segment("mpegts", 0);
    let first = stream
        .as_chunks::<188>()
        .0
        .iter()
        .position(|p| p.windows(4).any(|x| x == [0, 0, 1, 0xe0]))
        .unwrap();
    let start = first * 188;
    let pid = (stream[start + 1] & 31, stream[start + 2]);
    let next = stream[start + 188..]
        .as_chunks_mut::<188>()
        .0
        .iter_mut()
        .find(|p| (p[1] & 31, p[2]) == pid && p[3] & 16 != 0)
        .unwrap();
    next[3] ^= 8;
    assert!(Decoder::open(stream).is_err());
}
