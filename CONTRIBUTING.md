# Working on VioletSky

Keep the first screen focused on signing in. Use the shared VioletOS keyboard, native controls and plain language. Test a new interaction with reduced motion and large text.

Prepare the SDK with `python tools/prepare.py`. Run `cargo fmt --check`, `cargo test --locked --all-features --all-targets` and `python tools/build.py` before handing off a change. Update the notices with `python tools/notices.py` when dependencies change.

## Emulator checks

Place this repository under `apps/violetsky` in a prepared VioletOS development workspace. Start a disposable local emulator. Commands below assume the app directory and a running vdev service. The pixel checks use Pillow. Install a local FFmpeg CLI with libx264 for the generated test clips. The production build does not use the host encoder.

```powershell
python tools/build.py --fixtures
python tools/emulator.py --fixtures --test
```

The fixture build uses fictional accounts. Enter `sky.example` and any dummy password. Use `factor` and code `ABCD` for the two-step path, or `reject` for failure. Check chat on and off, replies, bookmarks, profile navigation, saving a draft, reopening the app and signing out. Use a fresh profile or sign out before changing binaries. If the install receipt says `persisted: false`, check the guest storage logs and restart with the same disk. Verify persistence on a writable profile before using a real account.

For audio and video, run `python tools/playback.py` after building with `--fixtures`. It boots a disposable emulator and compares flashes to short noise pulses from the virtual speaker. Check both in-feed autoplay and the expanded player. Confirm that the autoplay switch survives a restart, that swiping over the timeline scrolls and that videos stop offscreen. It does not access your microphone or send network requests to Bluesky. See [player checks](docs/video.md).

For live public data, use `cargo run --locked --example check` or build and install with `--preview`. The probe creates a short-lived, unused OAuth request and reads public data. The extra public-feed entry point only appears in that build. Test the production build separately with `python tools/build.py` then `python tools/emulator.py --test`. Never distribute a preview or fixture binary.

Use fictional data for screenshots of private views. Never commit credentials, captures, build artifacts or local paths. Write down what you tested and what remains unverified. If you used a coding agent, include the model when practical.
