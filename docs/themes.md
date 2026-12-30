# VioletSky themes

Open **Settings → Appearance → Custom**. Tap a saved theme to use it, or tap the pencil to change its name and colors. **Copy** starts a new theme from that palette. Choose **Dim**, **Light** or **Black** to switch back without losing any themes.

## Make a theme

Tap **New theme** to start with the current colors. Give it a name. The six circles control the accent, background (**Base**), surface, text, likes and reposts. Drag a slider, pick a swatch or tap the hex value to enter an exact color. The sample post changes as you work. Tap its heart, repost icon, text or accent to edit that color directly.

If **Fix contrast** appears, tap it to adjust colors that are hard to read. It keeps your background and may match the surface to it if the two are too far apart. Review the preview, then tap **Save & apply**.

## Share a theme

A `.theme` file is plain UTF-8 JSON. Try [Tidepool](../themes/tidepool.theme), [Sorbet](../themes/sorbet.theme) or [Twilight](../themes/twilight.theme).

```json
{
  "format": "violetsky.theme/1",
  "name": "Tidepool",
  "background": "#0B1920",
  "surface": "#142933",
  "text": "#F2FAFF",
  "accent": "#67E5D3",
  "like": "#FF829F",
  "repost": "#88DFAC"
}
```

- Include each field exactly once. The [JSON Schema](../themes/violetsky.theme.schema.json) describes the format. The full file must fit in 1,024 bytes.
- Give the theme a unique name of 1–24 characters. Avoid leading and trailing spaces, control characters, slashes and invisible formatting marks.
- Use six-digit RGB colors including the `#`. VioletSky derives button text, separators, secondary text and other supporting colors.
- Against both `background` and `surface`, `text` and `accent` need a [contrast ratio](https://www.w3.org/WAI/WCAG22/Understanding/contrast-minimum.html) of at least 4.5 to 1. The minimum for `like` and `repost` is 3 to 1. An imported theme must pass these checks before preview.

After [preparing the SDK](../README.md#build-and-run-on-windows), run the same validation as the app. On success this prints the compact JSON encoded as hexadecimal for the Agent. It sends nothing.

```sh
python tools/dev.py run --quiet --example theme -- themes/tidepool.theme
```

## Send with Violet Agent

Open **Custom → Import**, close the keyboard and ask your paired agent for a theme.

> Make a VioletSky theme called Pine. Use a dark green background, cream text and a pale gold accent. Check the colors and send a preview to my phone.

Use the paired [VioletOS App API](https://github.com/Immortal-Protocols/VioletOS/blob/99c37e251984cb8493636fa93b1cf7a61e081bf2/docs/app-api.md) action `app_api`. Each block below is the `args` object for one request.

**1. Find the foreground app.** Check that `result.app` is `violetsky` and `result.methods` includes `theme.import`.

```json
{"verb":"discover"}
```

**2. Send one preview.** Replace `7` with the returned process ID and `<hex>` with the validator output. Save the returned request ID.

```json
{
  "verb": "call",
  "pid": 7,
  "method": "theme.import",
  "payload": "<hex>"
}
```

**3. Read the reply.** Replace `1` with the request ID. While pending, poll with the same ID. Decode `result.payload` from hex into JSON.

```json
{"verb":"result","id":1}
```

A reply of `{"status":"preview"}` means VioletSky has opened a draft. The person on the phone reviews it and taps **Save & apply**. The method cannot read accounts, list themes, replace a file or approve the save. If a call times out, check the phone before sending again.

`busy` or `unavailable` means the app isn’t ready. Return to **Custom**, finish any edit and close the keyboard. For `invalid_theme`, `invalid_name` or `low_contrast`, fix the document and validate it again. VioletOS Preview accepts up to 208 bytes of compact JSON through its developer channel. The paired channel accepts 1,024.

## Import without App API

Any coding agent can create the same file. In **Custom → Import**, enter compact JSON in **Theme JSON** and tap **Review theme**. Alternatively, transfer the file directly using your device tools.

Use a fresh filename like `violetsky.tidepool.theme`. Use 1–32 ASCII letters, digits, hyphens or underscores between the dots. Avoid the `local-` prefix reserved for themes saved on the phone. A transfer to an existing filename can replace it.

For the **Windows emulator**, start the guest and transfer the file from the development workspace root.

```powershell
.\violet.cmd push apps/violetsky/themes/tidepool.theme violetsky.tidepool.theme
```

For a **development handset**, set up the [VioletOS USB tools](https://github.com/Immortal-Protocols/VioletOS/blob/99c37e251984cb8493636fa93b1cf7a61e081bf2/docs/developing-on-your-violet.md). Unlock the phone and enable **Settings → USB access**. Run this from the VioletSky folder in a Mac terminal and turn USB access off afterward.

```sh
fogona-host data-push=violetsky.tidepool.theme < themes/tidepool.theme
```

Reopen **Custom** or tap **Refresh files**, then tap the theme to use it. If a file is skipped, check the filename, contents and library limit.

## Storage

The library holds up to 32 themes on the device. Each row shows its file in `/data`. These files contain only the name, format version and colors. All accounts on this installation can use them. Choose a name you’re comfortable sharing.

VioletSky remembers a copy of the active colors with each saved account. Editing a file applies it to the current account. Other accounts keep their chosen colors until they select the updated theme. A temporary sign-in keeps its selection for that session. Deleting the active theme in the editor returns to the last built-in theme.

To copy a saved theme out of the emulator, use the exact filename from its row and a new local destination. This example exports the first local slot.

```powershell
.\violet.cmd pull violetsky.local-1.theme my-theme.theme
```
