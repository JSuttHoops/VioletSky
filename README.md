# VioletSky

A native Rust client for [Bluesky](https://bsky.app) on [VioletOS](https://github.com/Immortal-Protocols/VioletOS). Use your existing Bluesky-hosted account. No server, API key or separate social network is required.

**Private preview.** Development and testing use the Windows ARM64 emulator. Handset testing is still pending.

## Sign in

Enter your handle or email and your usual Bluesky password. Tap **Sign in**. If Bluesky asks for an email code, enter it on the next screen. Turn off **Direct messages** to use the app without chat.

VioletSky keeps your session in encrypted storage when the VioletOS vault is available. The operating system handles the device lock. VioletSky never reads your phone PIN or saves your Bluesky password. If an installation lacks vault access, you can keep the session in memory or choose a local passphrase under **Accounts**.

**Other ways to sign in** includes browser authorization. You can also use a [Bluesky app password](https://bsky.app/settings/app-passwords) in the regular password field. You only need one password. [Sign-in options and tradeoffs](docs/accounts.md)

## What you can do

- Switch between Following, Discover and your pinned feeds. Open threads, view profiles and search for people and posts.
- Write posts, threads, quotes and replies with the VioletOS keyboard. Attach photos, add alt text and keep local drafts.
- Follow accounts, like, repost, bookmark and share posts. Browse lists, starter packs and notifications.
- Read and send messages, react, review requests and mute conversations. Turn message access off in Accounts.
- Mute words or accounts, block, report and manage what appears on your timeline. Choose a theme, text size, reduced motion or data saver.

## Build on Windows

Use Rust stable, Python 3.12 or newer and Git. Run these commands in the repository root.

```powershell
rustup target add aarch64-unknown-linux-musl
python tools/prepare.py
cargo test --locked --all-features --all-targets
python tools/build.py
```

The preparation step fetches a [pinned VioletOS SDK](https://github.com/Immortal-Protocols/VioletOS/tree/f463ad0a553aa2a6525db57d155348500a086d3d) and installs Zig 0.14.1 under `build/`. To reuse an existing checkout or toolchain, set `VIOLETOS_SRC` or `VIOLETSKY_ZIG`. The build checks the static executable, manifest and size, then writes `build/release/violetsky-aarch64.elf`.

See [development and testing](CONTRIBUTING.md), [design references](docs/design.md) and [third-party notices](THIRD_PARTY.txt).
