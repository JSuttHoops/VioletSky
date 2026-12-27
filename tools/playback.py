"""Measure the two local A/V test clips on a disposable VioletOS guest.

The virtual speaker and a test strip on the virtual screen are sampled
directly. There is no guest microphone, Windows sound device or live account.
"""
from array import array
from contextlib import contextmanager
from pathlib import Path
import os
import re
import statistics
import sys
import tempfile
import threading
import time
from types import SimpleNamespace

from build import STORE_ASSET, check_variant

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT.parent.parent))
from vdev import mainline
from vdev.config import CACHE, HOST
from vdev.transport import Channel

sys.path.insert(0, str(HOST))
import emulator as host
from emulator_audio import AudioRing

APP = "violetsky"


def until(fn, what, timeout=18):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if fn():
            return
        time.sleep(0.04)
    raise TimeoutError(what)


@contextmanager
def guest_profile():
    """A disposable disk shared only across boots inside this context."""
    host.CACHE = CACHE
    print("Checking the configured VioletOS image",flush=True)
    with tempfile.TemporaryDirectory(prefix="player-", dir=ROOT / "build") as tmp:
        state = Path(tmp)
        identity = os.getenv("VIOLETSKY_TEST_GUEST")
        if identity:
            if not re.fullmatch("[a-f0-9]{64}", identity):
                raise ValueError("Expected a verified vdev guest identity")
            bundle = mainline.GUESTS / identity
            qemu = mainline.QEMU
            args = SimpleNamespace(qemu=None, bundle=bundle, state=state)
            if host.resolve_launch(args) != (qemu, bundle, state, identity):
                raise RuntimeError("Test guest or QEMU identity mismatch")
        else:
            qemu, bundle, _, identity = mainline.resolve(host)
        with host.StateLock(state):
            host.bind_profile(state, identity)

            @contextmanager
            def boot():
                guest = mainline.launch(host, qemu, bundle, state)
                try:
                    print("Starting a disposable guest",flush=True)
                    guest.wait_frame()
                    host.apply_studio_preferences(guest, timeout=120)
                    link = Channel(guest)
                    until(lambda: guest.keyboard.ready() and link.command(2).get("fg") == "home",
                          "VioletOS didn't reach Home", 90)
                    yield link
                finally:
                    guest.close()

            yield boot


@contextmanager
def guest_session():
    with guest_profile() as boot, boot() as link:
        yield link


class Trace:
    def __init__(self, guest, strip_y):
        self.strip_y = strip_y
        self.ram = guest.ram
        self.speaker = AudioRing(self.ram)
        self.samples = []
        self.done = threading.Event()
        self.thread = threading.Thread(target=self.record)

    def record(self):
        # Same steady sequence check and viewer acknowledgement as
        # read_frame_snapshot. Sample a single pixel of the test strip.
        seq_addr = host.FRAME_ADDR + host.FRAME_BYTES + 12
        pixel = host.FRAME_ADDR + (self.strip_y * host.WIDTH + 360) * 4
        deadline = time.perf_counter()
        last = None
        white = False
        while not self.done.is_set():
            now = time.perf_counter()
            seq = self.ram.word(seq_addr)
            if seq != last:
                color = self.ram.word(pixel) & 0xffffff
                if seq == self.ram.word(seq_addr):
                    self.ram.put(seq_addr + 4, seq)
                    last = seq
                    white = min(color & 255, (color >> 8) & 255, color >> 16) > 210
            if now >= deadline:
                data = array("h", self.speaker.playback(480))
                self.samples.append((now, white, max(map(abs, data))))
                # A fixed 48 kHz sink. Scheduling each block from 'now'
                # accumulates the host scheduler's latency on every read.
                deadline += 0.010
                if now-deadline > .16:
                    deadline=now
            time.sleep(0.002)

    def __enter__(self):
        self.thread.start()
        return self

    def __exit__(self, *_):
        self.done.set()
        self.thread.join()

    def report(self, kind, start, pause, resume, end):
        rows = [s for s in self.samples if start < s[0] < end]
        peak = max(p for _, _, p in rows)
        if peak < 20:
            raise AssertionError(f"{kind} produced no signal, peak {peak}")
        flashes, pulses = [], []
        prev_white, prev_loud = False, False
        for t, white, p in rows:
            loud = p >= peak * .25
            if white and not prev_white:
                flashes.append(t)
            if loud and not prev_loud and (not pulses or t - pulses[-1] > 0.24):
                pulses.append(t)
            prev_white, prev_loud = white, loud
        muted = [p for t, _, p in rows if pause + .35 < t < resume - .12]
        if not muted or max(muted):
            raise AssertionError("Speaker did not stop during pause and seek")
        pairs = []
        for t in flashes:
            diff = min((p - t for p in pulses), key=abs, default=10)
            if abs(diff) < .40:
                pairs.append((t, round(1000 * diff)))
        print(kind, "display", [round(t-start,2) for t in flashes],
              "speaker", [round(t-start,2) for t in pulses], "peak", peak,
              "speaker minus video in ms", [d for _, d in pairs], flush=True)
        if not any(t < pause for t, _ in pairs) or sum(t > resume for t, _ in pairs) < 2:
            raise AssertionError("Too few synchronized events before or after seek")
        if statistics.median(abs(d) for _, d in pairs) > 150:
            raise AssertionError("Median offset exceeded 150 ms")


def test(link):
    program = (ROOT / "build/fixtures" / STORE_ASSET).read_bytes()
    check_variant(program, "fixtures")
    print("Installing the offline fixture",flush=True)
    receipt = link.install(APP, "VioletSky", program)
    if receipt["bytes"] != len(program):
        raise ValueError("Invalid install receipt")
    link.command(5, APP)
    until(lambda: link.command(2).get("fg") == APP, "VioletSky did not start")

    def tap(x, y):
        if link.command(2).get("fg") != APP:
            raise RuntimeError("App lost focus")
        link.gesture(x, y)

    def accent(x, y):
        return link.guest.frame()[1].convert("RGB").getpixel((x, y)) == (180, 153, 255)

    until(lambda: accent(171, 1242), "Sign-in form")
    tap(238, 753)
    time.sleep(.66)
    link.type_text("sky.example")
    tap(241, 510)
    time.sleep(.46)
    link.type_text("fixture")
    tap(328, 890)
    # First card must start on its own inside the post. The other card
    # only takes over after we explicitly tap the expand control.
    for kind, strip, sound, play, seek in [
        ("mpegts inline", 690, (553, 725), (389, 839), (411, 975)),
        ("fmp4 expanded", 540, (652, 125), (360, 1454), (360, 1310)),
    ]:
        inline = kind.startswith("mpegts")
        if not inline:
            tap(643, 1268)
        with Trace(link.guest, strip) as trace:
            until(lambda: any(s[1] for s in trace.samples), f"No muted video for {kind}", 20)
            time.sleep(.18)
            if any(p > 20 for _, _, p in trace.samples):
                raise AssertionError("Playback must begin muted")
            start = time.perf_counter()
            tap(*sound)
            until(lambda: any(sample[2] > 20 for sample in trace.samples),
                  "No test pulse on the guest speaker", timeout=10)
            time.sleep(1.8)
            tap(*play)
            pause = time.perf_counter()
            time.sleep(.73)
            tap(*seek)
            time.sleep(2.0)
            tap(*play)
            resume = time.perf_counter()
            time.sleep(5.2)
            end = time.perf_counter()
            if not inline:
                tap(64, 125)
        trace.report(kind, start, pause, resume, end)
        lines=[line.partition("VioletSky ")[2] for line in link.guest.guest_log().splitlines()
               if "VioletSky " in line and any(word in line for word in ("segment ", "late by ", "video:", "seek"))]
        print("Decoder timings", lines[-10:],flush=True)
        time.sleep(.86)


if __name__ == "__main__":
    with guest_session() as connection:
        test(connection)
    print("Both formats passed pause, seek and synchronized playback.")
