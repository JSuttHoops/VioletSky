use super::*;
use crate::{
    fixtures::{FRIEND, ME},
    http::NETWORK,
};

fn first_launch() -> App {
    let mut app = App::new();
    let (seq, Job::Boot) = app.outgoing.pop_front().unwrap() else {
        panic!()
    };
    app.receive(seq, Ok(Event::Welcome(Mode::Device)));
    assert_eq!(app.gate, Some(Gate::Welcome));
    assert!(app.password.is_empty());
    app
}
fn challenge() -> App {
    let mut a = first_launch();
    a.handle = "sky.example".into();
    a.password.push_str("test");
    a.act(Action::ToggleChat);
    a.act(Action::Submit);
    let (seq, Job::Password { pass, chat, .. }) = a.outgoing.pop_front().unwrap() else {
        panic!()
    };
    assert!(!chat);
    assert!(a.password.is_empty());
    assert!(a.occupied);
    a.receive(seq, Ok(Event::Factor(pass)));
    assert_eq!(a.field, Some(Field::Factor));
    assert!(a.challenge);
    a
}

#[test]
fn direct_login_then_only_the_requested_email_code() {
    let mut a = challenge();
    a.factor.push_str("fixture");
    a.act(Action::Submit);
    let (
        _,
        Job::Password {
            pass, factor, chat, ..
        },
    ) = a.outgoing.pop_front().unwrap()
    else {
        panic!()
    };
    assert_eq!(&**pass, "test");
    assert_eq!(&**factor, "fixture");
    assert!(!chat);
    assert!(a.factor.is_empty() && a.password.is_empty());
}
#[test]
fn verification_secrets_stop_at_timeout_cancel_or_background() {
    for end in 0..4 {
        let mut a = challenge();
        a.factor.push_str("123456");
        match end {
            0 => a.act(Action::CancelFactor),
            1 => a.tick(120_001),
            2 => a.background(),
            _ => {
                a.field = Some(Field::Handle);
                a.handle.push('x');
                a.edited()
            }
        }
        assert!(!a.challenge);
        assert!(a.factor.is_empty() && a.password.is_empty());
    }
    let mut a = first_launch();
    a.handle = "sky.example".into();
    a.password.push_str("test");
    a.submit();
    let (seq, Job::Password { pass, .. }) = a.outgoing.pop_front().unwrap() else {
        panic!()
    };
    a.background();
    a.receive(seq, Ok(Event::Factor(pass)));
    assert!(!a.challenge);
    assert!(a.password.is_empty());
}
fn authenticated() -> App {
    let mut a = first_launch();
    a.handle = "sky.example".into();
    a.password.push_str("test");
    a.submit();
    let (seq, _) = a.outgoing.pop_front().unwrap();
    let mut state = State {
        mode: Some(Mode::Device),
        ..State::default()
    };
    state.current.profile.did = ME.into();
    state.current.chat = true;
    a.receive(seq, Ok(Event::Ready(Box::new(state))));
    assert!(a.gate.is_none());
    a
}
#[test]
fn account_loss_dismisses_any_private_sheet_and_late_results() {
    let mut a = authenticated();
    a.sheet = Some(Sheet::Drawer);
    a.field = Some(Field::Search);
    let seq = a.profile_request;
    a.receive(seq, Err(EXPIRED));
    assert!(a.sheet.is_none() && a.field.is_none());
    assert_eq!(a.gate, Some(Gate::Welcome));
    a.receive(seq, Ok(Event::Unread(56)));
    assert_eq!(a.unread, 0);
    a.act(Action::Back);
    assert_eq!(a.gate, Some(Gate::Welcome));
}
#[test]
fn close_locks_saved_keys_and_resume_requests_vault() {
    let mut a = authenticated();
    a.sheet = Some(Sheet::Drawer);
    a.background();
    assert!(matches!(a.outgoing.back(), Some((_, Job::Lock))));
    assert_eq!(a.gate, Some(Gate::Loading));
    assert!(a.sheet.is_none());
    a.foreground();
    assert!(matches!(a.outgoing.back(), Some((_, Job::Boot))));
}
#[test]
fn failed_sends_preserve_what_the_user_wrote_next() {
    let mut a = authenticated();
    a.open_chat(
        Chat {
            id: "1".into(),
            peer: Person {
                did: FRIEND.into(),
                ..Default::default()
            },
            ..Default::default()
        },
        None,
    );
    a.message = "First".into();
    a.act(Action::Send);
    let seq = a.request;
    a.message = "Second".into();
    a.act(Action::Send);
    assert_eq!(a.request, seq);
    a.receive(seq, Err(NETWORK));
    assert_eq!(a.message, "First\nSecond");
    assert!(a.outbox.is_none());
}
#[test]
fn tears_down_local_data_only_after_explicit_recovery_choice() {
    let mut a = first_launch();
    a.act(Action::Forget);
    assert!(a.outgoing.is_empty());
    a.gate = Some(Gate::Failed);
    a.act(Action::Recover);
    assert_eq!(a.gate, Some(Gate::Recover));
    assert!(a.outgoing.is_empty());
    a.act(Action::Back);
    assert!(matches!(a.outgoing.pop_front(), Some((_, Job::Boot))));
    a.occupied = false;
    a.gate = Some(Gate::Failed);
    a.act(Action::Recover);
    a.act(Action::Forget);
    assert!(matches!(a.outgoing.pop_front(), Some((_, Job::Forget))));
}
