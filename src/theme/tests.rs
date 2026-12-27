use super::*;
use files::{Library, Request};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};

const TIDE: &str = include_str!("../../themes/tidepool.theme");
const SUN: &str = include_str!("../../themes/sorbet.theme");
const NIGHT: &str = include_str!("../../themes/twilight.theme");

fn sample(input: &str) -> Theme {
    Theme::decode(input.as_bytes()).unwrap()
}

#[test]
fn shipped_themes_round_trip_and_fit_the_agent_and_preview_channels() {
    for input in [TIDE, SUN, NIGHT] {
        let t = sample(input);
        let raw = serde_json::to_vec(&t).unwrap();
        assert!(raw.len() <= 208);
        assert_eq!(Theme::decode(&raw).unwrap(), t);
        assert_eq!(
            serde_json::to_value(&t).unwrap(),
            serde_json::from_str::<serde_json::Value>(input).unwrap()
        );
        let p = t.palette();
        assert!(contrast(p.on, p.accent) >= 4.5);
        for color in [p.fg, p.dim, p.muted, p.alert, p.accent] {
            assert!(t.against_both(color, 4.5));
        }
    }
    for i in 0..3 {
        assert!(Theme::new(Palette::get(i)).readable());
    }
    assert_eq!(sample(&TIDE.replace("#67E5D3", "#67e5d3")), sample(TIDE));
}

#[test]
fn reject_ambiguous_versions_unknown_keys_and_non_rgb_values() {
    for invalid in [
        TIDE.replace("theme/1","theme/2"),
        TIDE.replace(r#""violetsky.theme/1""#,r#"{"violetsky.theme/1":null}"#),
        TIDE.replace("accent","account"),
        TIDE.replace('{',r#"{"name":"twice","#),
        TIDE.replace('{',r#"{"url":"https://example.invalid/","#),
        TIDE.replace("#67E5D3","#88FF00AA"),
        TIDE.replace("#67E5D3","#fff"),
        TIDE.replace("#67E5D3","67E5D3"),
        TIDE.replace("#67E5D3","#+fffff"),
        TIDE.replace("#67E5D3","#0123é"),
        format!("{TIDE}{{}}"),
        r##"["violetsky.theme/1","Tidepool","#0B1920","#142933","#F2FAFF","#67E5D3","#FF829F","#88DFAC"]"##.to_string()
    ] {
        assert!(Theme::decode(invalid.as_bytes()).is_err(),"{invalid}");
    }
    let mut big = TIDE.as_bytes().to_vec();
    big.resize(MAX_BYTES, b' ');
    assert_eq!(Theme::decode(&big).unwrap(), sample(TIDE));
    big.push(b' ');
    assert!(Theme::decode(&big).is_err());
}

#[test]
fn names_are_bounded_by_unicode_characters_and_never_interpreted_as_paths() {
    let mut t = sample(TIDE);
    t.name = "雪".repeat(24);
    assert!(t.validate().is_ok());
    t.name.push('雪');
    assert_eq!(t.validate(), Err(BAD_NAME));
    for name in [
        "",
        " spaced",
        "trailing ",
        "\n",
        "A\\B",
        "A/B",
        "a\u{202E}b",
        "\u{200B}",
        "\\..",
    ] {
        t.name = name.into();
        assert_eq!(t.validate(), Err(BAD_NAME));
    }
}

#[test]
fn repairing_contrast_keeps_the_background_and_passing_colors() {
    assert!((contrast(WHITE, BLACK) - 21.).abs() < 0.00001);
    let mut t = sample(TIDE);
    let prev = t.clone();
    t.accent = t.surface;
    assert_eq!(t.validate(), Err(LOW_CONTRAST));
    t.repair();
    assert_ne!(t.accent, t.surface);
    assert_eq!(t.like, prev.like);
    assert_eq!(t.repost, prev.repost);
    for n in 0..=255 {
        t.background = BLACK | (n * 0x010101);
        t.surface = BLACK | ((255 - n) * 0x010101);
        let bg = t.background;
        t.repair();
        assert!(t.readable());
        assert_eq!(t.background, bg);
        let restored = t.clone();
        t.repair();
        assert_eq!(restored, t);
    }
}

#[test]
fn sliders_round_trip_rgb_including_grays_and_extremes() {
    for red in (0..=255).step_by(17) {
        for green in (0..=255).step_by(17) {
            for blue in (0..=255).step_by(17) {
                let rgb = BLACK | red << 16 | green << 8 | blue;
                let hsv = Hsv::new(rgb);
                assert!(hsv.0.iter().all(|n| (0.0..=1.0).contains(n)));
                assert_eq!(hsv.color(), rgb);
            }
        }
    }
    assert_eq!(Hsv([0., 1., 1.]).color(), Hsv([1., 1., 1.]).color());
}

struct LibraryDir(PathBuf);
impl LibraryDir {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let path = std::env::temp_dir().join(format!(
            "sky-themes-{}-{}-{}",
            std::process::id(),
            crate::epoch(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for LibraryDir {
    fn drop(&mut self) {
        for entry in fs::read_dir(&self.0).unwrap() {
            fs::remove_file(entry.unwrap().path()).unwrap();
        }
        fs::remove_dir(&self.0).unwrap()
    }
}

#[test]
fn file_list_filters_invalid_names_contents_and_unrelated_data() {
    let dir = LibraryDir::new();
    let p = &dir.0;
    for (filename, contents) in [
        ("violetsky.summer_01.theme", TIDE),
        ("violetsky.spring-1.theme", SUN),
        ("violetsky.sessions", NIGHT),
        ("unrelated.theme", NIGHT),
        ("violetsky.old.theme.new", NIGHT),
        ("violetsky..theme", NIGHT),
        ("violetsky.local-1.theme", "invalid"),
        ("violetsky.sub.name.theme", NIGHT),
        ("violetsky.aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.theme", NIGHT),
    ] {
        fs::write(p.join(filename), contents).unwrap();
    }
    fs::write(p.join("violetsky.huge.theme"), [b' '; MAX_BYTES + 1]).unwrap();
    let lib = Library::scan(p).unwrap();
    assert_eq!(lib.skipped, 5);
    assert_eq!(lib.entries.len(), 2);
    assert_eq!(lib.entries[0].theme.name, "Sorbet");
    assert_eq!(lib.entries[1].theme.name, "Tidepool");
    let update = Library::run(p, Request::Save(sample(NIGHT), None)).unwrap();
    assert_eq!(update.library.entries[2].file, "violetsky.local-2.theme");
    assert_eq!(
        fs::read_to_string(p.join("violetsky.local-1.theme")).unwrap(),
        "invalid"
    );
    assert_eq!(
        fs::read_to_string(p.join("violetsky.sessions")).unwrap(),
        NIGHT
    );
}

#[test]
fn rename_copy_collisions_stale_edits_and_delete_only_touch_the_target_file() {
    let dir = LibraryDir::new();
    let p = &dir.0;
    let save = |t, old| Library::run(p, Request::Save(t, old));
    let t = sample(TIDE);
    let first = save(t.clone(), None).unwrap().library.entries.remove(0);
    let mut edit = t.clone();
    edit.name = "tIdEpool".into();
    assert!(matches!(save(edit.clone(), None), Err(files::NAME_TAKEN)));
    edit.name = "Bluebird".into();
    let next = save(edit.clone(), Some(first.clone()))
        .unwrap()
        .library
        .entries
        .remove(0);
    assert_eq!(first.file, next.file);
    assert_eq!(next.theme, edit);
    assert!(Library::run(p, Request::Delete(first.clone())).is_err());
    assert!(save(t.clone(), Some(first)).is_err());
    let extra = save(t, None).unwrap();
    assert_eq!(extra.library.entries.len(), 2);
    let mut fake = next.clone();
    fake.file = "violetsky.sessions".into();
    assert!(Library::run(p, Request::Delete(fake)).is_err());
    let after = Library::run(p, Request::Delete(next)).unwrap();
    assert_eq!(after.library.entries.len(), 1);
    assert_eq!(after.library.entries[0].theme, sample(TIDE));
}

#[test]
fn at_capacity_editing_and_reclaiming_a_slot_still_work() {
    let dir = LibraryDir::new();
    let p = &dir.0;
    for i in 0..files::MAX_THEMES {
        fs::write(
            p.join(format!("violetsky.x{i}.theme")),
            TIDE.replace("Tidepool", &format!("Tide {i}")),
        )
        .unwrap();
    }
    let lib = Library::scan(p).unwrap();
    assert!(Library::run(p, Request::Save(sample(NIGHT), None)).is_err());
    Library::run(
        p,
        Request::Save(sample(NIGHT), Some(lib.entries[0].clone())),
    )
    .unwrap();
    Library::run(p, Request::Delete(lib.entries[1].clone())).unwrap();
    assert!(Library::run(p, Request::Save(sample(SUN), None)).is_ok());
}
