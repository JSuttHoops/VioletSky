# Working on VioletSky

Keep the first screen focused on signing in. Use the shared VioletOS keyboard, native controls and plain language. Test a new interaction with reduced motion and large text.

Prepare the SDK with `python tools/prepare.py`. Run `python tools/dev.py fmt --check`, `python tools/dev.py test --all-features --all-targets` and `python tools/build.py` before handing off a change. Update the notices with `python tools/notices.py` when dependencies change.

## Emulator checks

Place this repository under `apps/violetsky` in a prepared VioletOS development workspace. Start a disposable local emulator. Commands below assume the app directory and a running vdev service. The pixel checks use Pillow. Install a local FFmpeg CLI with libx264 for the generated test clips. The production build does not use the host encoder.

```powershell
python tools/build.py --fixtures
python tools/dev.py test --all-features --all-targets -- --include-ignored
python tools/emulator.py --fixtures --test
```

Run `python tools/check_appearance.py` with the fixture build to check **Follow VioletOS** on a temporary Studio profile. Verify that toggling it restores the previous theme and that the preference survives a reboot.

The fixture build uses fictional accounts. Enter `sky.example` and any dummy password. Use `factor` and code `ABCD` for the two-step path, or `reject` for failure. Check chat on and off, replies, bookmarks, profile navigation, saving a draft, reopening the app and signing out. Use a fresh profile or sign out before changing binaries. If the install receipt says `persisted: false`, check the guest storage logs and restart with the same disk. Verify persistence on a writable profile before using a real account.

For audio and video, run `python tools/playback.py` after building with `--fixtures`. It boots a disposable emulator and compares flashes to short noise pulses from the virtual speaker. Check both in-feed autoplay and the expanded player. Confirm that the autoplay switch survives a restart, that swiping over the timeline scrolls and that videos stop offscreen. It does not access your microphone or send network requests to Bluesky. See [player checks](docs/video.md).

For live public data, use `python tools/dev.py run --example check` or build and install with `--preview`. The probe creates a short-lived, unused OAuth request and reads public data. The extra public-feed entry point only appears in that build. Test the production build separately with `python tools/build.py` then `python tools/emulator.py --test`. Never distribute a preview or fixture binary.

Use fictional data for screenshots of private views. Never commit credentials, captures, build artifacts or local paths. Write down what you tested and what remains unverified. If you used a coding agent, include the model when practical.

## Check custom themes

Validate themes using the [app parser](docs/themes.md#share-a-theme). When the format changes, update the schema, examples and compatibility tests together. Verify all three built-in palettes still work and an incoming preview can’t replace an unfinished edit.

With the fixture build, `python tools/record.py themes` tests creation, App API, file transfer, JSON entry, editing, copying, deletion and a cold reboot on a temporary disk. Use `python tools/record.py legacy` to check the file and manual paths on an older guest. To test another verified vdev image without changing the active profile, set `VIOLETSKY_TEST_GUEST` to its full 64-character identity.

## Check sign-in after a restart

Use a separate test profile and the production build. Keep your credentials out of terminal commands, screen recordings and logs.

1. Install once and check for `"persisted": true`. Sign in on the device with an authorized test account. Turn **Direct messages** off for a read-only check.
2. Scroll Following. Open the [public demo](https://bsky.app/profile/bsky.app/post/3n4dlnvtgi22g) through Search, wait for the progress bar to advance, then pause, drag the bar, expand and return to the thread.
3. Go Home and reopen VioletSky. This can reuse the running process. Then restart the emulator on the same disk and launch the installed app again **without reinstalling**. Confirm the process is new.
4. Refresh Following and open your own profile. Verify that new data loads and that **Settings → Accounts** still shows **Direct messages off**. The last page of Following can come from local storage, so seeing old posts alone doesn’t prove that sign-in worked.

## Verify a published release

Use Git, Python 3.12+ and Docker with Linux ARM64 support. From a clean, trusted [VioletOS checkout](https://github.com/Immortal-Protocols/VioletOS/tree/48a9ac79143ab8601586094563d27fc6f0e1bc88), run

```sh
git checkout --detach 48a9ac79143ab8601586094563d27fc6f0e1bc88
python3 tools/store_build.py verify JSuttHoops/VioletSky v0.1.2
```

The [upstream verifier](https://github.com/Immortal-Protocols/VioletOS/blob/48a9ac79143ab8601586094563d27fc6f0e1bc88/docs/store-releases.md#store-verification) rebuilds the tagged source and compares the whole ELF, including its permissions. A byte match is one step toward the separate maintainer review.

**Why two downloads?** Current Store updates with saved credentials need a native `.vbdl`. The [manual workflow](.github/workflows/violet-store.yml) separately checks that download. It splits the ELF’s VMF1 trailer into a manifest and a program, places the program at `bin/violetsky` with mode `0755` and runs the pinned VioletOS `tools/vbundle.py` packer in chunked mode. The bundle must match byte for byte and `violet-install.json` must bind its SHA-256 to the `account` slot. The ELF and bundle have different hashes.

## Package a Store release

1. Bump the version in `Cargo.toml`. If the version or dependencies change, run **Actions → Violet Store → Run workflow → lock** on the candidate branch. Review the generated `Cargo.lock`, run `python tools/dev.py fetch`, update the notices and commit the result. Keep all embedded assets in `src/`.
2. Run **build** on that exact commit. The read-only ARM64 job builds twice and compares both files. Alternatively, run `python3 tools/store_build.py build ../VioletSky --out ../candidate` from the pinned VioletOS checkout. Keep output outside the app repository.
3. With the same clean app commit checked out, unpack the two files in `../candidate` and run the following in the Windows workspace. The packaging script refuses a changed program, builder, tag source or test binary.

```powershell
python tools/dev.py fetch
python tools/test_release.py
python tools/release.py --input ../candidate
python tools/release.py --input ../candidate --check
python tools/check_release.py
```

The final check uses an empty disk, opens sign-in, exercises the keyboard and messages switch, reboots without reinstalling and stops at the system network prompt. For v21, also run `python tools/check_release.py --raw-elf` to test the Docker output directly. Some newer Preview builds run raw ELF files only in RAM without permissions. Use the native bundle for those builds.

4. Tag the exact `source_commit` from `violet-build.json` with the increasing version, such as `v0.1.2`. Publish all seven files in `build/store-0.1.2/` on the stable GitHub release. Include the VioletOS commit in the notes. Keep the publisher, package ID and [account slot](docs/accounts.md#store-updates) unchanged.
5. Compare GitHub’s asset digests with `SHA256SUMS` and run **verify** on the published tag. Send the verification log and both hashes to reviewers. A Preview test can’t establish whether a handset will migrate credentials.

## Rebuild the README media

Build the production, `--fixtures` and `--preview` variants first. Each take boots a fresh guest and leaves raw frames in `build/walkthrough/`. The `feed` and `public` takes open a public photography feed and a demo post without signing in. The offline reply stays in the editor.

```powershell
python tools/record.py welcome
python tools/record.py example
python tools/record.py themes
python tools/record.py feed
python tools/record.py public
```

For the feed alone, run `python tools/build.py --preview`, then `python tools/record.py feed`. Check the posts and their images before running `python tools/walkthrough.py --only feed`. The timeline changes over time. Keep the authors visible and leave private feeds out of the recording.

For the [Store preview](phone.png), confirm the first `welcome` frame shows the empty sign-in screen. Run `python tools/walkthrough.py --only store` to render it at 360 × 800. [Store looks for `phone.png`](https://github.com/Immortal-Protocols/VioletOS/blob/d7a09d8ff56c20ff4ce3fea7d662543e32ea2850/apps/open/store/src/looks.rs#L180-L187) at the repository root and draws its own frame.

Review the frames for unexpected content, permission prompts and loading states. With Playwright for Python, Microsoft Edge and FFmpeg installed, run `python tools/walkthrough.py`. Use `--only settings themes theme-import` to rebuild just the appearance recordings. If Gifsicle is on your path, the script uses mild lossy compression for the scrolling photos and lossless compression for the other GIFs. Use `--channel chrome` for Chrome or `--video-at 2.0` to pick another poster by time in seconds. Check the finished phone mockups and animated GIFs in `docs/media/` before committing. Keep raw frames and emulator profiles local.
