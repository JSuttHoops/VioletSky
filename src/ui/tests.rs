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
            ui.messages(&app, 180, 1040);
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
