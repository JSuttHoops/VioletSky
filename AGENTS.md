# VioletSky

- Read README.md and CONTRIBUTING.md. The app runs on VioletOS and connects directly to Bluesky.
- Keep account tokens and refresh rotation in the engine. Keep sign-in secrets out of command arguments, logs, telemetry, fixtures and screenshots.
- Use the offline transport for any test that would change an account or send a message. Use the public probe for read-only network checks.
- Keep generated assets reproducible. Run the host tests, the ARM64 build and relevant emulator checks. Report failures and device limits.
- Keep releases tied to a reviewed commit. Use the [Store packaging steps](CONTRIBUTING.md#package-a-store-release). Only publish a release with the maintainer’s permission.

## Send a custom theme

1. Read the [format and import steps](docs/themes.md) and start from one of the [examples](themes/). Include only the version, display name and six RGB colors. Keep the document within 1,024 UTF-8 bytes.
2. Run `python tools/dev.py run --quiet --example theme -- themes/tidepool.theme` with the intended file. Its output is the hex payload. With no Rust workspace, validate against the schema and check contrast before hex-encoding the compact JSON.
3. With **Settings → Appearance → Custom → Import** open, discover the foreground app through the paired VioletOS `app_api` action. Confirm `violetsky` advertises `theme.import`, call it once and poll the returned ID. Leave **Save & apply** to the person on the phone.
4. If App API is unavailable, offer the file for transfer as `violetsky.<slug>.theme` or provide the JSON for manual entry. Use a fresh slug. Never overwrite existing themes or touch unrelated app data.
