//! The VioletOS frame ABI with nonblocking reads, so Back remains responsive
//! even on a sleeping sensor. The SDK handles colour and portrait orientation.
use crate::{
    app::{App, Page},
    image::Photo,
};
use std::{
    fs::{File, OpenOptions},
    io::{ErrorKind, Read},
    os::unix::fs::OpenOptionsExt,
    time::{Duration, Instant},
};
use violet::{
    camera::{self, Develop, Frame, Info},
    canvas::{Canvas, Rect},
};

#[derive(Default)]
pub struct Finder {
    dev: Option<File>,
    buf: Vec<u8>,
    develop: Develop,
    next: u64,
    timeout: Option<Instant>,
    previous: Option<u32>,
    sensor: Option<u32>,
}
impl Finder {
    pub fn close(&mut self, a: &mut App) {
        self.dev = None;
        self.buf = vec![];
        self.next = 0;
        self.timeout = None;
        self.previous = None;
        self.sensor = None;
        a.editor.live = None;
    }
    fn fail(&mut self, a: &mut App, msg: &'static str) {
        self.close(a);
        a.editor.camera_error = Some(msg);
        a.dirty = true
    }
    pub fn tick(&mut self, a: &mut App) {
        if a.gate.is_some() || a.view().page != Page::Camera {
            if self.dev.is_some() {
                self.close(a)
            }
            return;
        }
        if a.editor.camera_error.is_some() || a.now < self.next {
            return;
        }
        if self.dev.is_none() {
            self.next = a.now + 190;
            match violet::sys("consent camera").as_str() {
                "allow" => match OpenOptions::new()
                    .read(true)
                    .custom_flags(libc::O_NONBLOCK)
                    .open("/dev/violet/camera")
                {
                    Ok(file) => {
                        self.dev = Some(file);
                        self.buf.resize(32 + (4 << 20), 0);
                        self.timeout = Some(Instant::now() + Duration::from_millis(8500));
                        self.develop = Develop::default()
                    }
                    Err(_) => self.fail(a, "Camera unavailable"),
                },
                "deny" => self.fail(a, "Camera access is off"),
                _ => (),
            }
            return;
        }
        if std::mem::take(&mut a.editor.flip) {
            if matches!(violet::sys("camera flip").as_str(), "0" | "1") {
                self.previous = self.sensor;
                self.timeout = Some(Instant::now() + Duration::from_millis(7500));
                self.develop = Develop::default();
                self.next = a.now + 100
            } else {
                a.notify("Camera switch unavailable")
            }
            return;
        }
        if self
            .timeout
            .is_some_and(|deadline| Instant::now() > deadline)
        {
            self.fail(a, "No response from the camera");
            return;
        }
        self.next = a.now + 38;
        let n = match self.dev.as_mut().unwrap().read(&mut self.buf) {
            Ok(n) if n >= 32 => n,
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::Interrupted) => return,
            _ => {
                self.fail(a, "Can’t read the camera");
                return;
            }
        };
        let word = |i: usize| u32::from_le_bytes(self.buf[i * 4..i * 4 + 4].try_into().unwrap());
        let info = Info {
            sequence: word(1),
            width: word(2),
            height: word(3),
            stride: word(4),
            format: word(5),
            sensor: word(6),
            state: word(7),
        };
        if word(0) != camera::MAGIC || info.state & 255 == camera::FAILED {
            self.fail(a, "Camera stopped");
            return;
        }
        if info.state & camera::TORN != 0
            || self.previous == Some(info.sensor)
            || info.state & 255 != camera::STREAMING
        {
            return;
        }
        if !(2..=4096).contains(&info.width)
            || !(2..=4096).contains(&info.height)
            || !matches!(info.format & 255, camera::RAW8 | camera::RAW10)
            || info.stride < info.width
            || u64::from(info.stride) * u64::from(info.height) > (n - 32) as u64
        {
            return;
        }
        self.previous = None;
        self.sensor = Some(info.sensor);
        let (w, h) = (info.height as usize / 2, info.width as usize / 2);
        let f = Frame {
            info,
            data: &self.buf[32..n],
        };
        self.develop.balance(&f);
        let mut canvas = Canvas::new(w, h);
        self.develop
            .draw(&f, &mut canvas, Rect::new(0, 0, w as i32, h as i32), 1);
        a.editor.live = Some(Photo {
            w,
            h,
            px: canvas.px.to_vec(),
        });
        self.timeout = Some(Instant::now() + Duration::from_secs(7));
        self.next = a.now + 68;
        a.dirty = true
    }
}
