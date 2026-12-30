use super::{
    codec::{Data, Decoder},
    playlist::{self, Movie, FORMAT, MAX_SEGMENT},
    *,
};
use crate::http::Result;
use std::{
    fs::File,
    io::Write,
    os::unix::fs::OpenOptionsExt,
    sync::{atomic::AtomicUsize, mpsc},
    thread,
    time::{Duration, Instant},
};
const UNAVAILABLE: Error = Error("Can’t open the player. Try again.");
const AUDIO_LEAD: u64 = 70;
#[cfg(feature = "offline-fixtures")]
use super::fixture::Patterns as Wire;
#[cfg(not(feature = "offline-fixtures"))]
use crate::http::Https as Wire;

// Bound outstanding HTTP workers even across repeated opens and closes.
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
struct Permit;
impl Drop for Permit {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Relaxed);
    }
}
pub(super) fn start(shared: Arc<Shared>, url: String, saver: bool) -> Result<()> {
    if ACTIVE.fetch_add(1, Relaxed) >= 2 {
        ACTIVE.fetch_sub(1, Relaxed);
        return Err(UNAVAILABLE);
    }
    let permit = Arc::new(Permit);
    thread::Builder::new()
        .name("clip".into())
        .stack_size(3 << 20)
        .spawn(move || {
            if let Err(e) = play(&shared, &url, saver, permit) {
                if !shared.stop.load(Relaxed) {
                    shared.update(|v| {
                        v.problem = Some(e);
                        v.playing = false;
                        v.buffering = false;
                    });
                    #[cfg(feature = "offline-fixtures")]
                    violet::log(e.0);
                }
            }
        })
        .map_err(|_| UNAVAILABLE)?;
    Ok(())
}

// Initial H.264 decode can be more expensive than a normal frame. Prime
// exactly one frame and its leading PCM while the preceding segment plays.
// Decoding the rest stays on the playback worker.
struct Prepared {
    decoder: Decoder,
    picture: Option<(i64, Photo)>,
    audio: Vec<(i64, Vec<u8>)>,
    index: usize,
}
impl Prepared {
    fn open(bytes: Vec<u8>) -> Result<Self> {
        let mut decoder = Decoder::open(bytes)?;
        let mut audio = Vec::new();
        let mut bytes_held = 0;
        loop {
            match decoder.next(false)? {
                Some((pts, Data::Video(photo))) => {
                    return Ok(Self {
                        decoder,
                        picture: Some((pts, photo)),
                        audio,
                        index: 0,
                    })
                }
                Some((pts, Data::Audio(pcm))) => {
                    bytes_held += pcm.len();
                    if bytes_held > 192_000 || audio.len() >= 64 {
                        return Err(FORMAT);
                    }
                    audio.push((pts, pcm.to_vec()))
                }
                _ => return Err(FORMAT),
            }
        }
    }
    fn next(&mut self, skip: bool) -> Result<Option<(i64, Data<'_>)>> {
        if let Some((pts, pcm)) = self.audio.get(self.index) {
            self.index += 1;
            return Ok(Some((*pts, Data::Audio(pcm))));
        }
        if let Some((pts, picture)) = self.picture.take() {
            return Ok(Some((pts, Data::Video(picture))));
        }
        self.decoder.next(skip)
    }
}

// Demand-fetch the current segment, then keep at most one segment ahead.
enum Task {
    Fetch(usize),
    // Keep the decoder in place as it moves between the two workers.
    Release(Box<Prepared>),
}
struct Queue {
    ask: mpsc::Sender<Task>,
    ready: mpsc::Receiver<(usize, Result<Box<Prepared>>)>,
    waiting: Option<usize>,
}
impl Queue {
    fn new(movie: Arc<Movie>, state: Arc<Shared>, permit: Arc<Permit>) -> Result<Self> {
        let (ask, work) = mpsc::channel::<Task>();
        let (finished, ready) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("clip data".into())
            .stack_size(2 << 20)
            .spawn(move || {
                let _guard = permit;
                for task in work {
                    let index = match task {
                        Task::Fetch(index) => index,
                        Task::Release(decoded) => {
                            drop(decoded);
                            continue;
                        }
                    };
                    if state.stop.load(Relaxed) {
                        break;
                    }
                    let Some(segment) = movie.segments.get(index) else {
                        break;
                    };
                    let prepared = playlist::fetch(&Wire, &segment.url, MAX_SEGMENT)
                        .map(|data| {
                            if movie.init.is_empty() {
                                data
                            } else {
                                let mut fmp4 = Vec::with_capacity(movie.init.len() + data.len());
                                fmp4.extend_from_slice(&movie.init);
                                fmp4.extend_from_slice(&data);
                                fmp4
                            }
                        })
                        .and_then(|data| {
                            if state.stop.load(Relaxed) {
                                return Err(UNAVAILABLE);
                            }
                            Prepared::open(data).map(Box::new)
                        });
                    if state.stop.load(Relaxed) || finished.send((index, prepared)).is_err() {
                        break;
                    }
                }
            })
            .map_err(|_| UNAVAILABLE)?;
        Ok(Self {
            ask,
            ready,
            waiting: None,
        })
    }
    fn prefetch(&mut self, index: usize) -> Result<()> {
        if self.waiting.is_none() {
            self.ask.send(Task::Fetch(index)).map_err(|_| UNAVAILABLE)?;
            self.waiting = Some(index);
        }
        Ok(())
    }
    fn load(&mut self, index: usize, state: &Shared) -> Result<Option<Box<Prepared>>> {
        let start = Instant::now();
        loop {
            if interrupted(state) {
                return Ok(None);
            }
            self.prefetch(index)?;
            match self.ready.recv_timeout(Duration::from_millis(35)) {
                Ok((n, data)) => {
                    self.waiting = None;
                    if n == index {
                        return data.map(Some);
                    }
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(UNAVAILABLE),
                _ => {
                    if start.elapsed().as_millis() > 140 {
                        state.update(|v| v.buffering = true)
                    }
                }
            }
        }
    }
}
struct Speaker(Option<File>);
impl Speaker {
    fn pcm(&mut self, bytes: &[u8], state: &Shared) {
        if state.muted.load(Relaxed) {
            self.0 = None;
            return;
        }
        if self.0.is_none() {
            self.0 = File::options()
                .write(true)
                .custom_flags(libc::O_NONBLOCK)
                .open("/dev/violet/audio")
                .ok();
        }
        if let Some(device) = self.0.as_mut() {
            let t = Instant::now();
            let mut at = 0;
            while at < bytes.len()
                && !interrupted(state)
                && !state.muted.load(Relaxed)
                && !state.paused.load(Relaxed)
            {
                match device.write(&bytes[at..]) {
                    Ok(0) => break,
                    Ok(n) => at += n,
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        if t.elapsed().as_millis() > 50 {
                            break;
                        }
                        thread::sleep(Duration::from_millis(3))
                    }
                    Err(_) => {
                        self.0 = None;
                        break;
                    }
                }
            }
        }
        if self.0.is_none() {
            state.muted.store(true, Relaxed);
            state.update(|v| {
                v.audio_problem = true;
                v.muted = true
            });
        }
    }
}
fn interrupted(s: &Shared) -> bool {
    s.stop.load(Relaxed) || s.requested.load(Relaxed) != NO_SEEK
}

struct Clock {
    base: u64,
    tick: Instant,
}
impl Clock {
    fn new(base: u64) -> Self {
        Self {
            base,
            tick: Instant::now(),
        }
    }
    fn now(&self) -> u64 {
        self.base + self.tick.elapsed().as_millis() as u64
    }
    fn wait(&mut self, target: u64, s: &Shared, out: &mut Speaker) -> bool {
        loop {
            if interrupted(s) {
                return false;
            }
            if s.muted.load(Relaxed) {
                out.0 = None
            }
            if s.paused.load(Relaxed) {
                out.0 = None;
                let freeze = self.now();
                while s.paused.load(Relaxed) && !interrupted(s) {
                    thread::sleep(Duration::from_millis(20))
                }
                *self = Self::new(freeze);
                continue;
            }
            let remaining = target.saturating_sub(self.now());
            if remaining == 0 {
                return true;
            }
            thread::sleep(Duration::from_millis(remaining.min(10)));
        }
    }
}

fn play(s: &Arc<Shared>, url: &str, saver: bool, permit: Arc<Permit>) -> Result<()> {
    let movie = Arc::new(playlist::open(&Wire, url, saver)?);
    if s.stop.load(Relaxed) {
        return Ok(());
    }
    s.update(|v| v.duration = movie.duration);
    let mut queue = Queue::new(movie.clone(), s.clone(), permit)?;
    let mut index = 0;
    let mut target = 0;
    #[cfg(feature = "offline-fixtures")]
    let mut since = Instant::now();
    let mut speaker = Speaker(None);
    let mut first_pts: Option<i64> = None;
    let mut clock = None::<Clock>;
    #[cfg(feature = "offline-fixtures")]
    let mut stats = (0u64, 0u64, 0u64);
    while !s.stop.load(Relaxed) {
        let seek = s.requested.swap(NO_SEEK, Relaxed);
        if seek != NO_SEEK {
            speaker.0 = None;
            target = seek;
            index = movie.seek_index(target);
            clock = None;
            #[cfg(feature = "offline-fixtures")]
            {
                since = Instant::now();
                stats = (0, 0, 0);
                violet::log("VioletSky seek");
            }
        }
        if index == movie.segments.len() {
            if let Some(c) = clock.as_mut() {
                if !c.wait(movie.duration, s, &mut speaker) {
                    continue;
                }
            }
            speaker.0 = None;
            s.paused.store(true, Relaxed);
            s.update(|v| {
                v.finished = true;
                v.position = movie.duration;
                v.playing = false;
                v.buffering = false
            });
            #[cfg(feature = "offline-fixtures")]
            violet::log(&format!(
                "VioletSky video: {} frames, {} PCM blocks, {} skipped, {} ms",
                stats.0,
                stats.1,
                stats.2,
                since.elapsed().as_millis()
            ));
            while !interrupted(s) {
                thread::sleep(Duration::from_millis(40))
            }
            continue;
        }
        let Some(mut decoder) = queue.load(index, s)? else {
            continue;
        };
        let has_audio = decoder.decoder.has_audio();
        s.update(|v| v.has_audio = Some(has_audio));
        let segment = &movie.segments[index];
        if index + 1 < movie.segments.len() {
            queue.prefetch(index + 1)?
        }
        #[cfg(feature = "offline-fixtures")]
        violet::log(&format!(
            "VioletSky segment {} ready after {} ms",
            index,
            since.elapsed().as_millis()
        ));
        let mut got_video = false;
        let mut origin = None;
        let mut present_first = clock.is_none();
        let mut skip = false;
        let mut packets = 0;
        #[cfg(feature = "offline-fixtures")]
        let mut worst = 0i64;
        // Timestamps stay on a single timeline across HLS segments. Rebase after
        // a discontinuity, a seek, or a slow network read instead of playing catch-up.
        while !interrupted(s) {
            let Some((pts, data)) = decoder.next(skip)? else {
                break;
            };
            packets += 1;
            if packets > 6000 {
                return Err(FORMAT);
            }
            let zero = *origin.get_or_insert_with(|| {
                let estimate = pts - segment.start as i64;
                let first = *first_pts.get_or_insert(estimate);
                if (estimate - first).unsigned_abs() > 450 {
                    first_pts = Some(estimate);
                    estimate
                } else {
                    first
                }
            });
            let at = pts.saturating_sub(zero).max(0) as u64;
            if at > segment.end + 2500 {
                return Err(FORMAT);
            }
            if matches!(data, Data::Video(_) | Data::Skipped) {
                got_video = true
            }
            if at + 50 < target {
                skip = at + 160 < target;
                continue;
            }
            let c = clock.get_or_insert_with(|| Clock::new(at));
            #[cfg(feature = "offline-fixtures")]
            {
                worst = worst.max(c.now() as i64 - at as i64)
            }
            // An earlier audio timestamp must never rewind the presentation clock.
            if matches!(data, Data::Video(_) | Data::Skipped) && c.now() > at + 420 {
                *c = Clock::new(at);
                skip = false;
            }
            match data {
                Data::Video(image) => {
                    if !present_first && !c.wait(at, s, &mut speaker) {
                        break;
                    }
                    if interrupted(s) {
                        break;
                    }
                    s.update(|v| {
                        v.frame = Some(Arc::new(image));
                        v.position = at.min(movie.duration);
                        v.buffering = false;
                    });
                    present_first = false;
                    #[cfg(feature = "offline-fixtures")]
                    {
                        stats.0 += 1
                    }
                    skip = c.now() > at + 140;
                }
                Data::Skipped => {
                    skip = c.now() > at + 140;
                    #[cfg(feature = "offline-fixtures")]
                    {
                        stats.2 += 1
                    }
                }
                Data::Audio(pcm) => {
                    #[cfg(feature = "offline-fixtures")]
                    {
                        stats.1 += 1
                    }
                    if s.muted.load(Relaxed) {
                        speaker.0 = None;
                        continue;
                    }
                    if present_first && s.paused.load(Relaxed) {
                        continue;
                    }
                    if !c.wait(at.saturating_sub(AUDIO_LEAD), s, &mut speaker) {
                        break;
                    }
                    if c.now() < at + 150 {
                        speaker.pcm(pcm, s)
                    }
                }
            }
        }
        // Release decoder allocations on the fetch worker. The next segment
        // can already be waiting in ready. Don't stall playback on teardown.
        // A release can only follow a matching receive, bounding the queue.
        let _ = queue.ask.send(Task::Release(decoder));
        if interrupted(s) {
            continue;
        }
        #[cfg(feature = "offline-fixtures")]
        violet::log(&format!("VioletSky late by at most {worst} ms"));
        if !got_video {
            return Err(FORMAT);
        }
        index += 1;
    }
    Ok(())
}
