# Account access

The default form calls Bluesky’s [createSession](https://docs.bsky.app/docs/api/com-atproto-server-create-session) over HTTPS. The password goes to `bsky.social` and is discarded after sign-in. If Bluesky needs an email code, VioletSky can hold the password in memory for up to two minutes on that screen. Leaving the app clears the pending password.

| Option | Who sees your password | What to expect |
| --- | --- | --- |
| Bluesky password | VioletSky and Bluesky | Direct sign-in. The credential can grant broad account access. Only use a build you trust. |
| App password | VioletSky receives only the dedicated password | Optional. Revoke it separately in Bluesky. Enable chat when creating it if you want messages. |
| Browser | Bluesky in your browser | The app receives a one-time code. Bluesky can show a development-client warning. |

Bluesky [recommends OAuth](https://atproto.com/guides/auth) for third-party clients. VioletSky’s experimental browser option uses the [localhost development exception](https://atproto.com/specs/oauth). It has no hosted client identity. Bluesky can show a warning or decline this flow. Use an app password if browser sign-in fails. The app verifies the issuer, account and data server, uses PKCE and DPoP, and rotates tokens on refresh.

<p align="center">
  <a href="media/welcome.gif"><picture><source media="(prefers-reduced-motion: reduce)" srcset="media/welcome.png"><img src="media/welcome.gif" width="280" alt="The direct message switch and the two browser sign-in options."></picture></a>
</p>

## Browser sign-in

Choose **Other ways to sign in** and open the address on the same device as the browser you choose.

- **Phone browser** uses a temporary loopback address. A browser that can run Bluesky’s sign-in page is required.
- **Computer browser** works with the development emulator only. Run `python tools/sign_in.py` from the app folder. The local helper sends the one-time redirect back over the emulator connection. Keep that connection private. The app holds the verifier, proof key and session tokens.

An open browser tab does not mean authorization succeeded. Return to VioletSky and wait for your timeline. Cancel or retry if approval times out.

## Messages

With direct sign-in, the switch controls what VioletSky does. Turning it off stops chat requests here. It cannot narrow the permissions of a regular account password. With browser sign-in, turning it off also omits chat access from the authorization request. A later change may require signing in again. None of these settings changes who can contact you on Bluesky.

## Saved sessions

VioletSky seals a random local key with the app-scoped VioletOS credential vault. Sessions, account preferences, drafts and the most recent Following page use authenticated encryption. The device handles its own screen lock. A development build that cannot use the vault defaults to temporary sessions. The optional local passphrase derives a wrapping key with Argon2id. In temporary mode only, changing Autoplay videos or Data saver saves those two switches as local defaults for future sign-ins. The two-byte file contains no account identifier or history.

## Store updates

VioletSky declares the `account` slot in its [Store update policy](https://github.com/Immortal-Protocols/VioletOS/blob/main/docs/store-releases.md#credential-bound-updates). On supported VioletOS versions, approve the update on the device. When the app opens it saves the replacement key wrapper before acknowledging the migration.

An earlier sideload can lack the publisher record required for a Store update. Save any drafts you need before changing installations. Removing the app clears its local data. If saved data won’t open, try unlocking the device or restoring the original build before choosing to erase anything.

Reset discards local drafts and sign-ins. It cannot revoke remote credentials. Normal sign-out removes the selected account’s local state and attempts to end that session on Bluesky.
