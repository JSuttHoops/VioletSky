//! VioletOS hardware integration. All typing, including secure input, uses
//! the OS keyboard, touch model, language keys, emoji picker and animation.
use crate::{
    app::{Action, App, Field, Gate},
    engine::Engine,
    gesture::Gesture,
    ui::Ui,
};
use std::{
    io,
    sync::mpsc::RecvTimeoutError,
    time::{Duration, Instant},
};
use violet::{
    device::*,
    keyboard::{self, Key, Keyboard},
    Fonts, Screen,
};

struct Input {
    field: Field,
    board: Keyboard,
    caught: bool,
}
impl Input {
    fn new(f: Field, motion: bool) -> Self {
        let mut board = Keyboard::with_action(f.action());
        if f.secret()
            || matches!(
                f,
                Field::Handle | Field::Recipient | Field::ThemeHex | Field::ThemeDocument
            )
        {
            board = board.without_emoji();
            board.exact = true
        }
        if motion {
            board.show()
        }
        Self {
            field: f,
            board,
            caught: false,
        }
    }
    fn top(&self) -> i32 {
        (self.board.top() * violet::faceplate::SCALE) as i32
    }
    fn apply(&mut self, a: &mut App, keys: Vec<Key>) {
        for k in keys {
            let f = self.field;
            if a.field != Some(f) {
                break;
            }
            if k == Key::Go {
                if self.board.emoji_search_input(k) {
                    a.dirty = true;
                    continue;
                }
                if f == Field::Handle {
                    a.act(Action::Focus(Field::Password))
                } else if f == Field::Password && a.challenge {
                    a.act(Action::Focus(Field::Factor))
                } else if matches!(f, Field::Post | Field::Bio) && a.input_for(f).len() < f.limit()
                {
                    a.edit(f).push('\n');
                    a.edited()
                } else {
                    a.act(Action::Submit)
                }
                break;
            }
            if self.board.press(k, a.edit(f), f.limit()) {
                a.edited()
            }
        }
    }
    fn event(&mut self, a: &mut App, e: Event) -> bool {
        if e.kind == TOUCH_DOWN {
            self.caught = e.y >= self.top()
        }
        if self.caught && matches!(e.kind, TOUCH_DOWN | TOUCH_UP | TOUCH_MOVE) {
            if e.kind == TOUCH_UP {
                self.caught = false
            }
            let context = if self.field.secret() {
                ""
            } else {
                a.input_for(self.field)
            };
            let keys = self.board.touch(e.kind, e.x, e.y, context);
            self.apply(a, keys);
            a.dirty = true;
            true
        } else if let Some(key) = keyboard::from_event(&e) {
            self.apply(a, vec![key]);
            true
        } else {
            false
        }
    }
}

fn system_appearance() -> crate::app::SystemAppearance {
    let look = violet::faceplate::look();
    crate::app::SystemAppearance::new(
        look.dark,
        look.settings.get("typeScale"),
        look.is("reduce", "on"),
    )
}

pub fn run() -> io::Result<()> {
    // Studio otherwise presents a light appearance to apps by default.
    // Register before Screen::open or the first cached Faceplate look.
    violet::faceplate::look::dark_too();
    let start = Instant::now();
    let mut screen = Screen::open()?;
    let events = violet::events()?;
    let mut canvas = screen.canvas();
    let mut ui = Ui::new();
    let mut a = App::new();
    a.system = system_appearance();
    ui.paint(&mut a);
    canvas.px.copy_from_slice(&ui.d.px);
    screen.show_all(&canvas);
    let mut ready = false;
    let mut offered = false;
    let engine = Engine::start("/data".into())?;
    let mut gesture = Gesture::default();
    let mut finder = crate::camera::Finder::default();
    let mut focused = true;
    let mut keys: Option<Input> = None;
    let mut fonts = None;
    // Older guests can commit a settings revision without posting CONFIG_CHANGED.
    // Stop checking the revision once the system demonstrates it sends events.
    let mut has_config_events = false;
    let mut next_revision_check = 0;
    let mut first = None;
    let mut last = 0;
    loop {
        let now = start.elapsed().as_millis() as u64;
        if focused {
            a.tick(now);
            gesture.tick(&mut a)
        }
        let mut appearance_changed = false;
        while let Some(e) = first.take().or_else(|| events.try_recv().ok()) {
            if e.kind == LIFECYCLE {
                has_config_events |= e.config_changed();
                appearance_changed |= violet::frame::refresh_appearance(&e);
                match e.value {
                    FOCUS_GAINED => {
                        focused = true;
                        a.foreground()
                    }
                    QUIT => {
                        a.clean_secrets();
                        return Ok(());
                    }
                    FOCUS_LOST | LOW_MEMORY => {
                        if e.value == LOW_MEMORY {
                            a.stop_video();
                            a.autoplay_suspended = true;
                        }
                        if e.value == FOCUS_LOST {
                            focused = false;
                            a.background()
                        }
                        finder.close(&mut a);
                        keys = None;
                        fonts = None;
                        gesture.reset(&mut a);
                        ui.images.trim(0);
                        ui.discard_frames();
                        ui.d.trim();
                        a.dirty = true
                    }
                    _ => (),
                }
                continue;
            }
            if !focused {
                continue;
            }
            if e.kind == APP_API {
                if let Ok(Some(request)) = violet::app_api::take() {
                    let response = if gesture.touching() || !a.accepts_theme() {
                        br#"{"status":"busy"}"#.as_slice()
                    } else {
                        a.agent_theme(&request.method, &request.payload)
                    };
                    let _ = request.respond(response);
                }
                continue;
            }
            if let Some(k) = keys.as_mut().filter(|k| Some(k.field) == a.field) {
                if k.event(&mut a, e) {
                    continue;
                }
            }
            if matches!(e.kind, TOUCH_DOWN | TOUCH_MOVE | TOUCH_UP) {
                if let Some(action) = gesture.touch(&mut a, &ui.d, e.kind, e.x, e.y, e.t_us) {
                    a.act(action)
                }
            } else if e.kind == KEY_DOWN && e.code == 0x129 {
                a.act(Action::Back)
            }
        }
        while let Some(job) = a.outgoing.pop_front() {
            if engine.send.send(job).is_err() {
                return Err(io::Error::other("Network worker stopped"));
            }
        }
        while let Ok((id, answer)) = engine.receive.try_recv() {
            a.receive(id, answer)
        }
        if focused
            && !has_config_events
            && a.settings().follow_system
            && now >= next_revision_check
            && !gesture.touching()
            && !gesture.moving()
        {
            next_revision_check = now + 1500;
            appearance_changed |= violet::faceplate::refresh();
        }
        if appearance_changed {
            a.system = system_appearance();
            a.dirty = true;
            fonts = None;
            ui.discard_frames();
            gesture.reset(&mut a);
        }
        if let Some(signal) = a.take_feedback() {
            if focused {
                violet::faceplate::feel::haptic(signal);
            }
        }
        // Only advertise while the user is looking at the import surface.
        // Legacy systems can still open .theme files. Avoid polling their API.
        let allow = focused && a.theme_endpoint();
        if allow != offered {
            offered = allow;
            if allow {
                a.studio.agent_available =
                    violet::app_api::advertise(&[crate::theme::METHOD]).is_ok();
            } else {
                let _ = violet::app_api::withdraw();
            }
            a.dirty = true;
        }
        if a.forget_media {
            ui.images.trim(0);
            ui.discard_frames();
            a.forget_media = false
        }
        if ui.images.poll() {
            a.dirty = true
        }
        let mut moving = false;
        if focused {
            finder.tick(&mut a);
            if a.field != keys.as_ref().map(|k| k.field) {
                let motion = !a.appearance().reduced && keys.is_none();
                keys = a.field.map(|f| Input::new(f, motion));
                a.dirty = true
            }
            if let Some(k) = keys.as_mut() {
                let t = Instant::now();
                moving = k.board.moving();
                k.board.advance(t);
                a.keys_top = k.top();
                let (actions, changed) = k.board.tick_at(t);
                k.apply(&mut a, actions);
                a.dirty |= changed || moving;
            } else {
                a.keys_top = 1520
            }
            moving |= gesture.moving() || ui.moving();
            let loading = matches!(a.gate, Some(Gate::Loading | Gate::Waiting | Gate::Welcome))
                || a.busy()
                || a.player.as_ref().is_some_and(|p| p.view.buffering);
            let frame = if a.browser.is_some() {
                500
            } else if matches!(a.gate, Some(Gate::Welcome)) {
                80
            } else {
                60
            };
            // Video-only updates do not need to lay out every post again.
            let region = if a.video_dirty && !a.dirty && !moving && gesture.pull == 0 && !loading {
                ui.update_movie(&a)
            } else {
                None
            };
            if let Some(r) = region {
                for y in r.1..r.bottom() {
                    let first = (y * 720 + r.0) as usize;
                    let range = first..first + r.2 as usize;
                    canvas.px[range.clone()].copy_from_slice(&ui.d.px[range])
                }
                screen.show(&canvas, violet::Rect::new(r.0, r.1, r.right(), r.bottom()));
                last = start.elapsed().as_millis() as u64;
                a.video_dirty = false;
            } else if a.dirty
                || a.video_dirty
                || moving
                || loading && now.saturating_sub(last) >= frame
            {
                ui.paint(&mut a);
                if gesture.pull > 0 {
                    ui.pull(&a, gesture.pull)
                }
                canvas.px.copy_from_slice(&ui.d.px);
                if let Some(k) = &keys {
                    let f = fonts.get_or_insert_with(Fonts::load);
                    if ui.light_keyboard() {
                        k.board.draw(&mut canvas, f)
                    } else {
                        k.board.draw_dark(&mut canvas, f)
                    }
                }
                screen.show_all(&canvas);
                last = start.elapsed().as_millis() as u64;
                ui.presented(now, last);
                moving |= ui.moving();
                if !ready && a.gate != Some(Gate::Loading) {
                    violet::log("VioletSky ready");
                    #[cfg(feature = "emulator-tests")]
                    violet::log(if a.mode == crate::store::Mode::Device {
                        "VioletSky device vault"
                    } else {
                        "VioletSky alternate storage"
                    });
                    ready = true
                }
            }
        }
        let wait = if !focused {
            300
        } else if moving
            || a.player
                .as_ref()
                .is_some_and(|p| p.view.playing || p.view.buffering)
        {
            12
        } else if a.view().page == crate::app::Page::Camera {
            32
        } else if a.pending_clip.is_some()
            || a.busy()
            || ui.images.busy()
            || keys.is_some()
            || a.gate == Some(Gate::Welcome)
        {
            40
        } else {
            210
        };
        first = match events.recv_timeout(Duration::from_millis(wait)) {
            Ok(e) => Some(e),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return Err(io::Error::other("Input stopped")),
        }
    }
}
