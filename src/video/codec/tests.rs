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

fn segment(mode: &str, n: usize) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("video-fixture")
        .join(mode);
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
                            .chunks_exact(4)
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
