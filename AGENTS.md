# VioletSky

- Read README.md and CONTRIBUTING.md. The app runs on VioletOS and connects directly to Bluesky.
- Keep account tokens and refresh rotation in the engine. Keep sign-in secrets out of command arguments, logs, telemetry, fixtures and screenshots.
- Use the offline transport for any test that would change an account or send a message. Use the public probe for read-only network checks.
- Keep generated assets reproducible. Run the host tests, the ARM64 build and relevant emulator checks. Report failures and device limits.
- Never publish this private project or change its visibility without permission.
