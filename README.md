# <img src="docs/media/violetsky.svg" width="40" height="40" alt="" align="middle"> VioletSky

VioletSky is a native [Bluesky](https://bsky.app) client for [VioletOS](https://github.com/Immortal-Protocols/VioletOS), written in Rust. Sign in with your existing Bluesky account to read your feeds, write posts and watch videos. You don’t need a server or an API key.

[![Bluesky’s public profile, VioletSky’s sign-in screen and a video playing in a thread on three Moto G Play 2024 mockups.](docs/media/violetsky.png)](docs/media/violetsky.png)

> **Private preview**
>
> I’ve tested sign-in, Following, profiles and [video playback](docs/video.md#emulator-results) in the ARM64 VioletOS emulator on Windows. A full reboot brought back the account and loaded new posts without asking for the password again. I’m still waiting for my Violet Phone to test it on the handset.

## Sign in

Enter your handle or email and your Bluesky password. Tap **Sign in**. If Bluesky sends an email code, enter it on the next screen. You can also use an [app password](https://bsky.app/settings/app-passwords) or choose **Other ways to sign in** for browser authorization.

Leave **Direct messages** on to use your inbox in VioletSky. Turn it off to stop chat requests on this device. You can change this later under **Settings → Accounts**. The switch doesn’t change who can message you on Bluesky.

VioletSky saves your session using the VioletOS credential vault and discards the password after sign-in. If the vault is unavailable, the session lasts until the app closes unless you set a local passphrase.

[Watch the sign-in walkthrough](docs/media/welcome.gif) · [Compare sign-in options](docs/accounts.md)

## Using VioletSky

<p align="center">
  <a href="docs/media/reply.gif"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/media/reply.png"><img src="docs/media/reply.gif" width="32%" alt="Writing a reply with the VioletOS keyboard and adding a second post."></picture></a>
  <a href="docs/media/video.gif"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/media/video.png"><img src="docs/media/video.gif" width="32%" alt="A video playing inside a post, paused, expanded and resumed in the thread."></picture></a>
  <a href="docs/media/settings.gif"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/media/settings.png"><img src="docs/media/settings.gif" width="32%" alt="Switching between Dim, Light and Black themes and turning autoplay off and on."></picture></a>
</p>

*These recordings use a fictional account for replies and settings, and [Bluesky’s public demo](https://bsky.app/profile/bsky.app/post/3n4dlnvtgi22g) for playback. Open a recording to see it at full size.*

- **Feeds.** Switch between Following, Discover and pinned feeds. Search for people or posts, or paste a Bluesky link to open a thread or profile.
- **Posts.** Write replies, quotes and threads with the VioletOS keyboard. Add photos and alt text, or save a draft on your phone.
- **Video.** One visible video starts muted when you stop scrolling. Tap to pause, drag the progress bar to seek or expand for 10-second skips. [Videos stream in short chunks](docs/video.md) without saving a file to your phone.
- **Community.** Follow people, repost, bookmark and share. Browse starter packs, lists and notifications. Review message requests, mute conversations and block or report accounts.
- **Settings.** Choose Dim, Light or Black, adjust text size and reduce motion. Turn off **Autoplay videos** to play only on tap. **Data saver** requests a smaller stream when available.

This preview doesn’t support video uploads, live streams, captions, background playback or push notifications. Browser sign-in uses a development flow.

## What is VioletOS?

[VioletOS](https://github.com/Immortal-Protocols/VioletOS) is the open-source operating system for the [Violet Phone](https://tellviolet.com/). VioletSky uses its keyboard and credential vault. It [requests network access, the camera and audio output](manifest.txt) to connect to Bluesky, take photos and play sound.

## Build and run on Windows

Install Rust stable, Python 3.12 or newer, Git and Docker Desktop with Linux containers. Docker builds the video decoder. Run these commands from the repository root.

```powershell
rustup target add aarch64-unknown-linux-musl
python tools/prepare.py
cargo test --locked --all-features --all-targets
python tools/build.py
```

The build uses a [pinned VioletOS SDK](https://github.com/Immortal-Protocols/VioletOS/tree/f463ad0a553aa2a6525db57d155348500a086d3d) and Zig 0.14.1. It checks the permissions and size of `build/release/violetsky-aarch64.elf`. To reuse a local checkout or toolchain, set `VIOLETOS_SRC` or `VIOLETSKY_ZIG`.

For the Windows emulator, place this repository under `apps/violetsky` in a prepared VioletOS development workspace. Start the emulator, then run `python tools/emulator.py` from the app folder. Check that the install reports `"persisted": true` before signing in. Keep the same app identity across updates so the vault can reopen your session.

[Development and testing](CONTRIBUTING.md) · [Design references](docs/design.md) · [Third-party notices](THIRD_PARTY.txt)
