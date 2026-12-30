# <img src="docs/media/violetsky.svg" width="40" height="40" alt="" align="middle"> VioletSky

VioletSky is a native [Bluesky](https://bsky.app) client for [VioletOS](https://github.com/Immortal-Protocols/VioletOS), written in Rust. Sign in with your existing Bluesky account to read your feeds, write posts and watch videos. You don’t need a server or an API key.

[![Bluesky’s public profile, VioletSky’s sign-in screen and a video playing in a thread on three Moto G Play 2024 mockups.](docs/media/violetsky.png)](docs/media/violetsky.png)

> **Developer’s note**
>
> I’m waiting for my Violet Phone. On Windows I’ve tested VioletSky in the ARM64 VioletOS emulator, including a saved sign-in across a reboot in an earlier build. For v0.1.2 I checked the sign-in controls, permission prompt and [video playback](docs/video.md#emulator-results). If you try it on a phone, [tell me which OS version you used and how it went](https://github.com/JSuttHoops/VioletSky/issues).

## Install from Violet Store

Open **Store**, search for **VioletSky** by **JSuttHoops** and tap **Get** or **Install**. If the search comes up empty, choose **Add an app** or **+** and enter `github.com/JSuttHoops/VioletSky`.

Use a current VioletOS build with [credential migration](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/store-releases.md#credential-bound-updates). Install updates through Store so it can verify the publisher and transfer your saved sign-in. Removing the app deletes local drafts, themes and sessions.

[Latest release](https://github.com/JSuttHoops/VioletSky/releases/latest) · [Account access](docs/accounts.md) · [Custom themes](#custom-themes)

### What changed in v0.1.2

VioletSky now builds with the [Violet Store Docker workflow](https://github.com/Immortal-Protocols/VioletOS/blob/48a9ac79143ab8601586094563d27fc6f0e1bc88/docs/store-releases.md#store-verification). The player uses Rust decoders for H.264 and AAC. Videos still play inline, start muted and expand on tap.

The [release](https://github.com/JSuttHoops/VioletSky/releases/tag/v0.1.2) includes the tagged source, the ARM64 ELF and `violet-build.json` for anyone who wants to [reproduce the build](CONTRIBUTING.md#verify-a-published-release). Store uses a native bundle containing that program and its permissions to support saved sign-ins across updates. VioletOS maintainers review releases separately.

## Sign in

Enter your handle or email and a password, then tap **Sign in**. A dedicated [Bluesky app password](https://bsky.app/settings/app-passwords) lets you revoke VioletSky’s access separately. You can also use your Bluesky password. If Bluesky sends an email code, enter it on the next screen.

Leave **Direct messages** on to use your inbox in VioletSky. If you use an app password, enable chat access when you create it. Turn the switch off to stop chat requests on this device. You can change this later under **Settings → Accounts**. The switch doesn’t change who can message you on Bluesky.

VioletSky saves your session using the VioletOS credential vault and discards the password after sign-in. If the vault is unavailable, the session lasts until the app closes unless you set a local passphrase.

To try experimental [browser sign-in](docs/accounts.md#browser-sign-in), tap **Other ways to sign in**. Bluesky may show a development-client warning.

[Watch the sign-in walkthrough](docs/media/welcome.gif) · [Compare sign-in options](docs/accounts.md)

## Using VioletSky

Switch between Following, Discover and pinned feeds. You can also paste a Bluesky link into Search to open a feed, thread or profile. In [v0.1.1](https://github.com/JSuttHoops/VioletSky/releases/tag/v0.1.1), a swipe carries the feed forward and a tap stops it.

<p align="center">
  <a href="docs/media/feed.gif"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/media/feed.png"><img src="docs/media/feed.gif" width="38%" alt="Scrolling through photos in the Landscape Photography feed and returning to the first post."></picture></a>
  <a href="docs/media/reply.gif"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/media/reply.png"><img src="docs/media/reply.gif" width="38%" alt="Writing a reply with the VioletOS keyboard and adding a second post."></picture></a>
</p>

*Recorded in the ARM64 emulator. The preview build opens the public [Landscape Photography feed](https://bsky.app/profile/bluesky.photography/feed/landscapes) without signing in. The reply uses a fictional account. Tap either recording to enlarge it.*

- **Write a post** with the VioletOS keyboard. Add photos and alt text, reply, quote, start a thread or save a draft on your phone.
- **Find people and posts** in Search, lists and starter packs. Follow accounts, repost, bookmark and share.
- **Manage your inbox** and notifications. Review message requests, mute conversations and block or report accounts.

### Video and settings

One visible video starts muted when you stop scrolling. Tap to pause, drag the progress bar to seek or expand for 10-second skips. [Videos stream in short chunks](docs/video.md) without saving a file to your phone.

<p align="center">
  <a href="docs/media/video.gif"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/media/video.png"><img src="docs/media/video.gif" width="38%" alt="A video playing inside a post, paused, expanded and resumed in the thread."></picture></a>
  <a href="docs/media/settings.gif"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/media/settings.png"><img src="docs/media/settings.gif" width="38%" alt="Switching between Dim, Light and Black themes and turning autoplay off and on."></picture></a>
</p>

*The player shows [Bluesky’s public demo](https://bsky.app/profile/bsky.app/post/3n4dlnvtgi22g). The settings example uses a fictional account.*

Turn off **Autoplay videos** to play only on tap. **Data saver** requests a smaller stream when available. In **Appearance**, choose Dim, Light, Black or a [custom theme](#custom-themes), adjust text size and reduce motion.

## What’s next

We’re exploring video uploads, captions, live streams and background playback. We also want to make browser sign-in reliable enough for everyday use.

You can already check **Notifications** inside VioletSky. We’d like to add **push notifications** for replies, mentions and direct messages. For that, we need VioletOS to reliably deliver alerts while the phone is locked or the app is closed.

Two upstream proposals cover [how VioletOS displays alerts](https://github.com/Immortal-Protocols/VioletOS/pull/384) and [how a running app can stay connected through screen lock](https://github.com/Immortal-Protocols/VioletOS/pull/330). Delivering new alerts after you close the app still needs separate support.

## Follow VioletOS

In **Settings → Appearance**, turn on **Follow VioletOS** to match your phone’s light or dark appearance, post text size and reduced motion preference. VioletSky maps these to its own Light and Dim palettes and three text sizes. Turn the switch off to restore your previous choices, including custom colors. Picking a theme switches back to manual control.

The switch starts off to preserve existing settings. **Disable haptics** silences VioletSky’s touch feedback. The phone’s own haptics setting always takes priority.

## Custom themes

Open **Settings → Appearance → Custom**. Tap **New theme**, give it a name and try colors on a sample post. Pick a swatch, drag the sliders or enter a hex value. **Save & apply** adds your theme to the list. Tap the pencil to edit it or make a copy.

<p align="center">
  <a href="docs/media/themes.gif"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/media/themes.png"><img src="docs/media/themes.gif" width="38%" alt="Naming a theme Sunset, adjusting the accent and like colors, then saving it."></picture></a>
  <a href="docs/media/theme-import.gif"><picture><source media="(prefers-reduced-motion: reduce)" srcset="docs/media/theme-import.png"><img src="docs/media/theme-import.gif" width="38%" alt="Reviewing a Tidepool theme sent through the VioletOS App API, saving it and switching themes."></picture></a>
</p>

Choose **Import** to preview a theme from Violet Agent or enter JSON. You can also transfer a `.theme` file and tap **Refresh files**. I tested direct import through the emulator’s App API. Pairing with a physical phone still needs testing.

[Theme format and agent instructions](docs/themes.md) · [Tidepool](themes/tidepool.theme) · [Sorbet](themes/sorbet.theme) · [Twilight](themes/twilight.theme)

## What is VioletOS?

[VioletOS](https://github.com/Immortal-Protocols/VioletOS) is the open-source operating system for the [Violet Phone](https://tellviolet.com/). VioletSky uses its keyboard and credential vault. It [requests network access, the camera and audio output](manifest.txt) to connect to Bluesky, take photos and play sound.

## Build and run on Windows

Install Rust stable, Python 3.12 or newer and Git. From the app folder, run

```powershell
rustup target add aarch64-unknown-linux-musl
python tools/prepare.py
python tools/dev.py test --all-features --all-targets
python tools/build.py
```

The root manifest belongs to the Store workspace. `tools/dev.py` prepares a local workspace using the same sources and lockfile. The Windows build uses [VioletOS 48a9ac7](https://github.com/Immortal-Protocols/VioletOS/tree/48a9ac79143ab8601586094563d27fc6f0e1bc88) and Zig 0.14.1. For an existing checkout or toolchain, set `VIOLETOS_SRC` or `VIOLETSKY_ZIG`.

For a local emulator, place this repository under `apps/violetsky` in a prepared vdev workspace. Start a **disposable** emulator and run `python tools/emulator.py --test` from the app folder. It packages the development executable with its permissions and checks the sign-in screen. Keep personal accounts on the Store installation.

## License

[VioletSky is MIT licensed](LICENSE). The [release notices](THIRD_PARTY.txt) cover third-party fonts and libraries. The notices archive includes the original [MPL-2.0](licenses/MPL-2.0.txt) source packages for Symphonia.

[Development and testing](CONTRIBUTING.md) · [Design references](docs/design.md) · [Video support](docs/video.md)
