# VioletSky

A native Rust client for [Bluesky](https://bsky.app) on [VioletOS](https://github.com/Immortal-Protocols/VioletOS). Use your existing Bluesky-hosted account. No server, API key or separate social network is required.

**Private preview.** Tested in the VioletOS ARM64 emulator on Windows. Handset testing is pending.

## Sign in

Enter your handle or email and your usual Bluesky password. Tap **Sign in**. If Bluesky asks for an email code, enter it on the next screen. Leave **Direct messages** on to use your inbox here. Turn it off to stop chat requests from this app.

VioletSky keeps your session in encrypted storage when the VioletOS vault is available. The operating system handles the device lock. VioletSky never reads your phone PIN or saves your Bluesky password. If an installation lacks vault access, you can keep the session in memory or choose a local passphrase under **Accounts**.

**Other ways to sign in** includes browser authorization. You can also use a [Bluesky app password](https://bsky.app/settings/app-passwords) in the regular password field. You only need one password. [Sign-in options and tradeoffs](docs/accounts.md)

## What you can do

- Switch between Following, Discover and your pinned feeds. Open a thread, view profiles or search for people and posts. Paste a Bluesky link into Search to go straight to it.
- [Watch videos](docs/video.md) in posts. They play muted when you stop scrolling. Tap to pause, tap the speaker for sound or expand the video to use the 10-second controls.
- Write posts, threads, quotes and replies with the VioletOS keyboard. Attach photos, add alt text and keep local drafts.
- Follow accounts, like, repost, bookmark and share posts. Browse lists, starter packs and notifications.
- Read and send messages, react, review requests and mute conversations. Turn message access off in Accounts.
- Mute words or accounts, block, report and manage what appears on your timeline. Choose a theme, text size, reduced motion or data saver.

## Video and mobile data

VioletSky streams one video at a time. You can start watching before the whole video arrives. It keeps a short buffer in memory and saves no video files.

Open your avatar → **Settings**. Turn off **Autoplay videos** to load clips only when you tap them. **Data saver** requests a smaller stream when available. Both playback modes can use mobile data.

## Build on Windows

Use Rust stable, Python 3.12 or newer, Git and Docker Desktop with Linux containers. Docker builds the video decoder. Run these commands in the repository root.

```powershell
rustup target add aarch64-unknown-linux-musl
python tools/prepare.py
cargo test --locked --all-features --all-targets
python tools/build.py
```

The preparation step fetches a [pinned VioletOS SDK](https://github.com/Immortal-Protocols/VioletOS/tree/f463ad0a553aa2a6525db57d155348500a086d3d) and installs Zig 0.14.1 under `build/`. To reuse an existing checkout or toolchain, set `VIOLETOS_SRC` or `VIOLETSKY_ZIG`. The build checks the static executable, manifest and size, then writes `build/release/violetsky-aarch64.elf`.

## Test on VioletOS

In a prepared VioletOS development workspace, put the repository under `apps/violetsky` and start the emulator. From this folder, run `python tools/emulator.py` to install the production executable. Keep the same app identity across updates so the credential vault can reopen your saved session.

VioletSky publishes photos and text. Video uploads, live streams, background playback and push notifications aren’t included. Browser authorization uses the development loopback flow. The [account guide](docs/accounts.md) explains what works without a server.

See [development and testing](CONTRIBUTING.md), [design references](docs/design.md) and [third-party notices](THIRD_PARTY.txt).
