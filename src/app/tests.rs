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

#[test]
fn paging_uses_a_rolling_window_and_keeps_the_visible_row_still() {
    let mut v = View::stream(Stream::List("at://example".into()));
    let page = |start: usize| Chunk {
        rows: (start..start + PAGE)
            .map(|i| {
                Item::Person(Person {
                    did: format!("did:{i}"),
                    ..Default::default()
                })
            })
            .collect(),
        members: (start..start + PAGE)
            .map(|i| (format!("did:{i}"), i.to_string()))
            .collect(),
        cursor: format!("next-{start}"),
        ..Default::default()
    };
    v.first_page(page(0));
    for start in (PAGE..(PAGE * 40)).step_by(PAGE) {
        v.heights = vec![92; v.content.rows.len()];
        let n = v.heights.len();
        v.y = 92 * (n as i32 - 5);
        let before = v.content.rows[n - 5].key().to_string();
        v.append_page(page(start));
        assert_eq!(v.content.rows[(v.y / 92) as usize].key(), before);
        assert!(v.content.rows.len() <= MAX_ROWS && v.content.members.len() <= MAX_ROWS);
        assert_eq!(v.content.cursor, format!("next-{start}"));
    }
    assert!(v.trimmed);
    let cursor = v.content.cursor.clone();
    v.append_page(Chunk {
        cursor,
        ..Default::default()
    });
    assert!(v.content.cursor.is_empty());
}

#[test]
fn delayed_refresh_preserves_scrolled_feed_and_active_menu() {
    for menu in [false, true] {
        let mut a = authenticated();
        let Page::Stream(stream) = a.view().page.clone() else {
            panic!()
        };
        a.view_mut().content.rows.push(Item::Notice("older".into()));
        a.load(false);
        let seq = a.view().loading.unwrap();
        if menu {
            a.sheet = Some(Sheet::Post(0))
        } else {
            a.view_mut().y = 257
        }
        let new = Chunk {
            rows: vec![Item::Notice("new".into())],
            ..Default::default()
        };
        a.receive(seq, Ok(Event::Page(stream, String::new(), Box::new(new))));
        assert_eq!(a.view().content.rows[0].key(), "older");
        if menu {
            a.act(Action::Close)
        }
        a.act(Action::Refresh);
        assert_eq!(a.view().content.rows[0].key(), "new");
        assert_eq!(a.view().y, 0);
    }
}

#[test]
fn disabling_chat_clears_every_entry_point_and_discards_late_responses() {
    let mut a = authenticated();
    a.user.chat_granted = true;
    a.open_chat(
        Chat {
            id: "one".into(),
            ..Default::default()
        },
        None,
    );
    let seq = a.view().loading.unwrap();
    a.message.push_str("unsent");
    a.field = Some(Field::Message);
    a.sheet = Some(Sheet::Conversation);
    a.tabs[1].push(View::new(Page::Contacts(Contact::Message)));
    a.receive(seq, Ok(Event::ScopeChanged));
    a.receive(
        seq,
        Ok(Event::Page(
            Stream::Messages("one".into()),
            String::new(),
            Box::default(),
        )),
    );
    assert!(!a.user.chat && !a.user.chat_granted && a.channel.is_none());
    assert!(a.message.is_empty() && a.sheet.is_none() && a.field.is_none());
    assert!(a.tabs.iter().all(|stack| stack.len() == 1));
    a.open_chat(Chat::default(), None);
    assert!(a.channel.is_none());
}

#[test]
fn shared_url_routes_to_thread_and_is_not_a_suggestion_query() {
    let mut a = authenticated();
    a.field = Some(Field::Search);
    a.query = "https://bsky.app/profile/example.org/post/xyz".into();
    a.edited();
    a.tick(410);
    assert!(!a.outgoing.iter().any(|(_, j)| matches!(j, Job::Suggest(_))));
    a.submit();
    assert_eq!(
        a.view().page,
        Page::Stream(Stream::Thread(
            "at://example.org/app.bsky.feed.post/xyz".into()
        ))
    );
}
#[test]
fn leaving_the_extra_account_form_locks_the_original_account() {
    let mut a = authenticated();
    a.others = vec![a.user.profile.clone()];
    a.act(Action::Login);
    a.password.push_str("dummy");
    a.background();
    assert!(a.password.is_empty());
    assert!(matches!(a.outgoing.back(), Some((_, Job::Lock))));
    assert_eq!(a.gate, Some(Gate::Loading));
}

fn clip(post: &str) -> crate::video::Clip {
    crate::video::Clip {
        post: post.into(),
        url: "fixture".into(),
    }
}

#[test]
fn autoplay_waits_for_scroll_and_releases_offscreen_or_background_video() {
    let mut a = authenticated();
    let first = clip("first");
    let second = clip("second");
    a.visible_clip(Some(first.clone()));
    a.tick(280);
    a.scroll(42);
    a.visible_clip(Some(first));
    a.tick(340);
    a.visible_clip(Some(second.clone()));
    a.tick(652);
    a.visible_clip(Some(second.clone()));
    assert!(a.player.is_none());
    a.tick(690);
    a.visible_clip(Some(second.clone()));
    let p = a.player.as_ref().unwrap();
    assert_eq!(p.clip, second);
    assert!(p.view.playing && p.view.muted && !p.manual);
    assert!(a.sheet.is_none());
    a.visible_clip(None);
    assert!(a.player.is_none());
    a.visible_clip(Some(second.clone()));
    a.background();
    a.tick(1300);
    a.visible_clip(Some(second));
    assert!(a.player.is_none() && a.pending_clip.is_none());
}

#[test]
fn autoplay_defaults_on_but_an_account_can_save_tap_only_playback() {
    let mut a = authenticated();
    let existing: Settings = serde_json::from_str("{}").unwrap();
    assert!(!existing.disable_autoplay && !a.settings().disable_autoplay);
    let card = clip("example");
    a.visible_clip(Some(card.clone()));
    a.act(Action::Setting(11));
    assert!(a.pending_clip.is_none());
    let Some((_, Job::Settings(saved))) = a.outgoing.back() else {
        panic!("Missing saved settings")
    };
    let persisted: Settings = serde_json::from_slice(&serde_json::to_vec(&saved).unwrap()).unwrap();
    assert!(persisted.disable_autoplay);
    a.tick(1100);
    a.visible_clip(Some(card.clone()));
    assert!(a.player.is_none() && a.pending_clip.is_none());
    a.act(Action::Play(card.clone()));
    let p = a.player.as_mut().unwrap();
    assert!(p.manual && p.view.muted && p.view.playing);
    p.view.position = 2400;
    p.view.playing = false;
    a.visible_clip(Some(card.clone()));
    assert!(a.sheet.is_none());
    a.act(Action::Expand(card.clone()));
    assert_eq!(a.sheet, Some(Sheet::Video));
    a.act(Action::Close);
    a.visible_clip(Some(card));
    let p = a.player.as_ref().unwrap();
    assert_eq!(p.view.position, 2400);
    assert!(!p.view.playing);
    a.visible_clip(Some(clip("another")));
    assert!(a.player.is_none() && a.pending_clip.is_none());
    a.act(Action::Setting(11));
    assert!(!a.settings().disable_autoplay);
}

#[test]
fn an_overlay_suppresses_all_media_until_the_feed_is_visible() {
    let mut a = authenticated();
    let post = clip("hidden");
    a.act(Action::Play(post.clone()));
    a.act(Action::Drawer);
    a.tick(800);
    a.visible_clip(Some(post.clone()));
    assert!(a.player.is_none() && a.pending_clip.is_none());
    a.act(Action::Close);
    a.autoplay_suspended = true;
    a.visible_clip(Some(post.clone()));
    assert!(a.pending_clip.is_none());
    a.scroll(5);
    a.visible_clip(Some(post));
    assert!(a.pending_clip.is_some());
}

fn at_custom() -> App {
    let mut a = authenticated();
    a.outgoing.clear();
    a.act(Action::Push(Page::Settings));
    a.act(Action::Theme(ThemeAction::Open));
    assert!(!a.accepts_theme());
    let (id, Job::Themes(crate::theme::files::Request::Scan)) = a.outgoing.pop_front().unwrap()
    else {
        panic!()
    };
    a.receive(
        id,
        Ok(Event::Themes {
            update: crate::theme::files::Update {
                library: Default::default(),
                change: crate::theme::files::Change::Scanned,
            },
            selection_saved: true,
        }),
    );
    a
}

const IMPORT: &[u8] = include_bytes!("../../themes/tidepool.theme");

#[test]
fn agent_can_only_offer_one_preview_on_an_idle_custom_page() {
    use crate::theme::METHOD;
    let unavailable = br#"{"status":"unavailable"}"#;
    let mut a = first_launch();
    assert_eq!(a.agent_theme(METHOD, IMPORT), unavailable);
    let mut a = at_custom();
    assert!(a.accepts_theme());
    assert_eq!(a.agent_theme("theme.read", IMPORT), unavailable);
    assert_eq!(
        a.agent_theme(METHOD, b"{}"),
        br#"{"status":"invalid_theme"}"#
    );
    a.act(Action::Theme(ThemeAction::Import));
    a.act(Action::Focus(Field::ThemeDocument));
    assert_eq!(a.agent_theme(METHOD, IMPORT), unavailable);
    a.studio.document = "unsaved".into();
    a.act(Action::HideKeys);
    assert_eq!(a.agent_theme(METHOD, IMPORT), unavailable);
    a.act(Action::Back);
    assert!(matches!(a.sheet, Some(Sheet::Confirm(..))));
    a.act(Action::Theme(ThemeAction::Discard));
    assert_eq!(a.agent_theme(METHOD, IMPORT), br#"{"status":"preview"}"#);
    assert_eq!(a.view().page, Page::ThemeEditor);
    assert_eq!(a.agent_theme(METHOD, IMPORT), unavailable);
    assert!(a.studio.via_agent && a.theme_endpoint());
    assert!(a.outgoing.is_empty() && a.settings().custom_theme.is_none());
    a.act(Action::Back);
    assert_eq!(a.view().page, Page::Themes);
    a.background();
    assert!(!a.theme_endpoint());
    assert_eq!(a.agent_theme(METHOD, IMPORT), unavailable);
}

#[test]
fn manual_import_can_be_corrected_discarded_or_saved_after_a_failed_write() {
    use ThemeAction as T;
    let mut a = at_custom();
    a.act(Action::Theme(T::Import));
    a.act(Action::Focus(Field::ThemeDocument));
    a.studio.document = "bad".into();
    a.act(Action::Submit);
    assert_eq!(a.view().page, Page::ThemeImport);
    a.studio.document = String::from_utf8(IMPORT.into()).unwrap();
    a.act(Action::Submit);
    assert!(a.field.is_none() && !a.studio.via_agent && a.studio.document.is_empty());
    a.act(Action::Theme(T::Hex));
    a.studio.hex = "FFG".into();
    a.act(Action::Submit);
    assert_eq!(a.field, Some(Field::ThemeHex));
    a.studio.hex = "fFcCaA".into();
    a.act(Action::Submit);
    assert_eq!(a.studio.draft.accent, 0xffffccaa);
    let draft = a.studio.draft.clone();
    a.act(Action::Theme(T::Save));
    let (id, Job::Themes(_)) = a.outgoing.pop_front().unwrap() else {
        panic!()
    };
    a.act(Action::Back);
    assert!(a.studio.busy());
    a.receive(id, Err(crate::http::STORAGE));
    assert_eq!(a.view().page, Page::ThemeEditor);
    assert_eq!(a.studio.draft, draft);
    assert!(a.settings().custom_theme.is_none());
    a.act(Action::Back);
    assert!(matches!(a.sheet, Some(Sheet::Confirm(..))));
    a.act(Action::Theme(T::Discard));
    assert_eq!(a.view().page, Page::Themes);
    assert!(a.settings().custom_theme.is_none() && a.outgoing.is_empty());
}

#[test]
fn editing_a_copy_cannot_replace_the_original_or_select_it_on_cancel() {
    use crate::theme::{files::Entry, Theme};
    use ThemeAction as T;
    let mut a = at_custom();
    let original = Theme::decode(IMPORT).unwrap();
    a.studio.library.entries.push(Entry {
        file: "violetsky.wave.theme".into(),
        theme: original.clone(),
    });
    a.act(Action::Theme(T::Apply(0)));
    assert_eq!(a.settings().custom_theme, Some(original.clone()));
    a.outgoing.clear();
    a.act(Action::Theme(T::Edit(0)));
    a.act(Action::Theme(T::Duplicate));
    assert!(a.studio.original.is_none() && a.studio.draft.name.is_empty());
    a.studio.draft.name = original.name.to_uppercase();
    a.act(Action::Submit);
    a.act(Action::Theme(T::Save));
    assert_eq!(a.field, Some(Field::ThemeName));
    assert!(a.outgoing.is_empty());
    a.studio.draft.name = "泡".repeat(25);
    a.edited();
    assert_eq!(a.studio.draft.name.chars().count(), crate::theme::MAX_NAME);
    a.act(Action::Submit);
    a.act(Action::Theme(T::Save));
    assert!(matches!(
        a.outgoing.back(),
        Some((_, Job::Themes(crate::theme::files::Request::Save(_, None))))
    ));
    assert_eq!(a.studio.library.entries[0].theme, original);
    assert_eq!(a.settings().custom_theme, Some(original));
}

#[test]
fn touch_signals_respect_quiet_mode_and_confirm_writes_on_success() {
    let mut a = App::new();
    a.gate = None;
    a.occupied = false;
    a.act(Action::Setting(8));
    assert_eq!(a.take_feedback(), None);
    a.receive(
        81,
        Ok(Event::Applied(Box::new(crate::api::Outcome::Bookmark(
            "test".into(),
            true,
        )))),
    );
    assert_eq!(a.take_feedback(), None);
    a.act(Action::Setting(8));
    assert_eq!(a.take_feedback(), Some("commit"));
    assert_eq!(a.take_feedback(), None);
    a.receive(
        82,
        Ok(Event::Applied(Box::new(crate::api::Outcome::Like(
            "test".into(),
            "like".into(),
        )))),
    );
    assert_eq!(a.take_feedback(), Some("commit"));
    a.receive(
        83,
        Ok(Event::Applied(Box::new(crate::api::Outcome::Reported))),
    );
    assert_eq!(a.take_feedback(), Some("success"));
    a.hidden = true;
    a.feedback = Some("error");
    assert_eq!(a.take_feedback(), None);
}
