use super::*;
use crate::engine::Event;
use crate::store::Mode;

#[test]
fn first_screen_has_one_password_and_no_registration_steps() {
    let mut app = App::new();
    let (seq, _) = app.outgoing.pop_front().unwrap();
    app.receive(seq, Ok(Event::Welcome(Mode::Device)));
    let mut ui = Ui::new();
    ui.paint(&mut app);
    let actions = |ui: &Ui| ui.d.hits.iter().map(|(_, a)| a.clone()).collect::<Vec<_>>();
    let buttons = actions(&ui);
    for key in [
        A::Focus(Field::Handle),
        A::Focus(Field::Password),
        A::Submit,
        A::ToggleChat,
    ] {
        assert_eq!(buttons.iter().filter(|&a| a == &key).count(), 1);
    }
    assert!(!buttons
        .iter()
        .any(|a| matches!(a, A::Focus(Field::Factor | Field::Local) | A::OAuth(_))));
    app.act(A::sheet(Sheet::PasswordHelp));
    ui.paint(&mut app);
    assert!(actions(&ui).contains(&A::OAuth(false)));
    assert!(!actions(&ui).contains(&A::Submit));
}
#[test]
fn messages_contain_every_glyph_in_the_measured_bubble() {
    let mut app = App::new();
    let mut ui = Ui::new();
    for size in [28, 31, 36] {
        ui.sz = size;
        for body in [
            "Meet at seven?",
            "See you by the lake 🐢",
            "今日は。",
            "Line one\nLine two",
            "A message with more than one line of text and a short final line.",
        ] {
            ui.d.reset();
            ui.d.px.fill(ui.p.bg);
            app.view_mut().content.rows = vec![Item::Message(Message {
                sender: "other".into(),
                body: body.into(),
                ..Default::default()
            })];
            ui.messages(
                &app,
                180,
                1040,
                &mut vec![-1; app.view().content.rows.len()],
            );
            let rect =
                ui.d.hits
                    .iter()
                    .find(|(_, a)| matches!(a, A::Row(0, Op::Menu)))
                    .unwrap()
                    .0;
            let after = &ui.d.px[(rect.bottom() * 720) as usize..(1040 * 720) as usize];
            assert!(
                after.iter().all(|px| *px == ui.p.bg),
                "overflow for {body}, size {size}"
            );
        }
    }
}
#[test]
fn transitions_finish_and_sensitive_views_drop_the_outgoing_buffer() {
    let mut app = App::new();
    app.gate = None;
    let mut ui = Ui::new();
    ui.begin_transition(&mut app);
    app.slide = 1;
    ui.begin_transition(&mut app);
    assert!(ui.anim.moving());
    ui.anim.paint(&mut ui.d, 120);
    ui.anim.paint(&mut ui.d, 240);
    assert!(!ui.anim.moving());
    for panel in [Sheet::Drawer, Sheet::ChatAccess] {
        app.sheet = Some(panel);
        ui.begin_transition(&mut app);
        assert!(ui.anim.moving());
        app.gate = Some(Gate::Welcome);
        ui.begin_transition(&mut app);
        assert!(!ui.anim.moving());
        app.gate = None;
        app.sheet = None;
        ui.begin_transition(&mut app);
    }
    app.user.settings.reduced = true;
    app.slide = 1;
    ui.begin_transition(&mut app);
    assert!(!ui.anim.moving());
}
#[test]
fn long_descriptions_and_the_last_muted_word_are_reachable() {
    let mut a = App::new();
    let (seq, _) = a.outgoing.pop_front().unwrap();
    a.receive(seq, Ok(Event::Welcome(Mode::Memory)));
    a.gate = None;
    let mut ui = Ui::new();
    a.act(A::Push(Page::Description(
        "Video description".into(),
        "Line of alt text.\n".repeat(64),
    )));
    ui.paint(&mut a);
    assert!(a.view().extent > 400);
    a.act(A::Back);
    a.user.settings.words = (0..100).map(|i| format!("word {i}")).collect();
    a.act(A::Push(Page::Moderation));
    ui.paint(&mut a);
    a.scroll(25000);
    ui.paint(&mut a);
    assert!(ui
        .d
        .hits
        .iter()
        .any(|(r, hit)| *hit == A::RemoveWord(99) && r.bottom() <= 1550));
}

#[test]
fn video_tap_targets_respect_the_card_and_feed_clip() {
    use crate::video::{Clip, Control};
    let mut a = App::new();
    let (seq, _) = a.outgoing.pop_front().unwrap();
    a.receive(seq, Ok(Event::Welcome(Mode::Device)));
    a.gate = None;
    let mut ui = Ui::new();
    let post = Post {
        video: "fixture".into(),
        ..Post::default()
    };
    let key = Clip {
        post: "host#".into(),
        url: post.video.clone(),
    };
    let r = R(120, 150, 560, 320);
    ui.d.clip = R(0, 190, 720, 1000);
    ui.video_card(&a, &post, r, 22, "host");
    assert_eq!(ui.d.at(300, 179), None);
    assert_eq!(ui.d.at(390, 320), Some(A::Play(key.clone())));
    assert_eq!(ui.d.at(630, 240), Some(A::Expand(key.clone())));
    assert!(a.player.is_none());
    a.act(A::Play(key.clone()));
    let p = a.player.as_mut().unwrap();
    p.view.has_audio = Some(true);
    p.view.duration = 8000;
    ui.video_card(&a, &post, r, 22, "host");
    assert_eq!(ui.d.at(543, 242), Some(A::Video(Control::Sound)));
    assert_eq!(ui.d.at(361, 450), Some(A::Scrub(142, 516)));
    assert_eq!(ui.d.at(350, 300), Some(A::Play(key.clone())));
    assert_eq!(ui.videos.take(), Some(key));
    ui.d.reset();
    ui.d.clip = R(0, 177, 720, 1267);
    ui.video_card(&a, &post, R(26, 664, 668, 1002), 22, "host");
    assert_eq!(ui.d.at(360, 1426), Some(A::Scrub(48, 624)));
    assert!(ui.d.at(360, 1450).is_none());
}

#[test]
fn custom_hit_targets_work_with_large_text_and_reduced_motion() {
    use crate::{app::ThemeAction as T, gesture::Gesture, theme::Role};
    let mut a = App::new();
    a.gate = None;
    a.occupied = false;
    a.user.settings.reduced = true;
    a.user.settings.text_size = 2;
    let mut ui = Ui::new();
    a.act(A::Push(Page::Settings));
    ui.paint(&mut a);
    assert_eq!(ui.d.at(630, 544), Some(A::Theme(T::Open)));
    a.act(A::Push(Page::Themes));
    ui.paint(&mut a);
    assert_eq!(ui.d.at(655, 120), Some(A::Theme(T::Refresh)));
    assert_eq!(ui.d.at(203, 577), Some(A::Theme(T::New)));
    a.act(A::Theme(T::Import));
    ui.paint(&mut a);
    assert_eq!(ui.d.at(362, 1100), Some(A::Focus(Field::ThemeDocument)));
    a.act(A::Back);
    a.act(A::Theme(T::New));
    ui.paint(&mut a);
    assert_eq!(ui.d.at(200, 574), Some(A::Focus(Field::ThemeName)));
    assert_eq!(ui.d.at(585, 690), Some(A::Theme(T::Hex)));
    for (x, y, role) in [
        (243, 445, Role::Repost),
        (411, 445, Role::Like),
        (574, 274, Role::Accent),
        (270, 359, Role::Text),
        (96, 278, Role::Surface),
        (599, 361, Role::Background),
    ] {
        assert_eq!(ui.d.at(x, y), Some(A::Theme(T::Select(role))));
    }
    let hsv = a.studio.hsv;
    for (i, y) in [958, 1084, 1210].into_iter().enumerate() {
        let col = 154;
        let mut expected = hsv;
        expected.0[i] = col as f32 / crate::app::TRACK_WIDTH as f32;
        let pos = (y * W + crate::app::TRACK_LEFT + col) as usize;
        assert_eq!(ui.d.px[pos], expected.color());
        let thumb = (hsv.0[i] * crate::app::TRACK_WIDTH as f32).round() as i32;
        assert_eq!(
            ui.d.px[(y * W + crate::app::TRACK_LEFT + thumb) as usize],
            a.studio.draft.accent
        );
    }
    for (i, role) in Role::ALL.into_iter().enumerate() {
        let act = ui.d.at(95 + i as i32 * 106, 805).unwrap();
        assert_eq!(act, A::Theme(T::Select(role)));
        a.act(act);
        ui.paint(&mut a);
        assert!(!ui.d.rails.moving());
    }
    a.act(A::Theme(T::Select(Role::Accent)));
    let mut g = Gesture::default();
    let old = a.settings().palette();
    for (i, y) in [958, 1084, 1210].into_iter().enumerate() {
        assert_eq!(ui.d.at(320, y), Some(A::Theme(T::Slider(i))));
        g.touch(&mut a, &ui.d, 1, 85, y, 1_000);
        g.touch(&mut a, &ui.d, 2, 300, y, 50_000);
        assert_eq!(g.touch(&mut a, &ui.d, 3, 718, y, 90_000), None);
        assert_eq!(a.studio.hsv.0[i], 1.);
        assert_eq!(a.view().page, Page::ThemeEditor);
        assert_eq!(a.settings().palette(), old);
    }
    a.slide_color(2, 0);
    ui.paint(&mut a);
    assert_eq!(ui.d.at(300, 1475), Some(A::Theme(T::Repair)));
    a.act(A::Theme(T::Repair));
    ui.paint(&mut a);
    assert_eq!(ui.d.at(300, 1475), Some(A::Theme(T::Save)));
    assert_eq!(a.settings().palette(), old);
}

#[test]
fn live_appearance_keeps_manual_theme_and_invalidates_only_size_changes() {
    use crate::app::SystemAppearance;
    let mut a = App::new();
    a.gate = None;
    a.occupied = false;
    a.user.settings.custom_theme =
        Some(crate::theme::Theme::decode(include_bytes!("../../themes/tidepool.theme")).unwrap());
    let manual = a.palette();
    a.act(A::Push(Page::Settings));
    let mut ui = Ui::new();
    ui.paint(&mut a);
    assert_eq!(ui.d.at(640, 650), Some(A::Setting(12)));
    assert_eq!(ui.d.at(400, 390), Some(A::Push(Page::Moderation)));
    assert_eq!(ui.d.at(300, 805), Some(A::Setting(4)));
    a.tabs[0][0].heights = vec![250];
    a.system = SystemAppearance::new(false, "100%", false);
    a.act(A::Setting(12));
    ui.paint(&mut a);
    assert_eq!(ui.p, Palette::get(1));
    assert_eq!(a.tabs[0][0].heights, vec![250]);
    assert!(ui.d.at(300, 805).is_none());
    a.system = SystemAppearance::new(true, "125%", true);
    ui.paint(&mut a);
    assert_eq!(ui.p, Palette::get(0));
    assert!(a.tabs[0][0].heights.is_empty());
    assert!(ui.reduce);
    assert_eq!(ui.sz, 36);
    a.act(A::Setting(12));
    ui.paint(&mut a);
    assert_eq!(ui.p, manual);
    assert_eq!(ui.sz, 31);
    assert!(!ui.reduce);
    a.act(A::Setting(12));
    a.act(A::Setting(2));
    assert!(!a.settings().follow_system);
    assert_eq!(a.palette(), Palette::get(2));
}
