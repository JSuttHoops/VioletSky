"""Check appearance on the Studio emulator with a fictional account."""
from playback import APP, guest_profile, host, until
from record import open_settings, steps, visit_settings


def check(link, light):
    # Check the selected tab as well as the background after animations settle.
    accent, tab, background = (
        ((104, 68, 201), 270, (253, 253, 255)) if light
        else ((180, 153, 255), 90, (17, 18, 24))
    )

    def ready():
        frame = link.guest.frame()[1]
        return (frame.getpixel((12, 375)) == background
                and frame.getpixel((tab, 586)) == accent)

    until(ready, "Expected Light" if light else "Expected Dim")
    print("Light" if light else "Dim", flush=True)


if __name__ == "__main__":
    with guest_profile() as boot:
        with boot() as link:
            open_settings(link)
            for enabled in (True, False, True):
                steps(link, (638, 650), .8)
                check(link, enabled)
            # Simulate a companion committing system preferences without a
            # focus transition. Only this disposable guest receives the blob.
            original = host.STUDIO_PREFS
            try:
                dark = original.replace(b"fp.appearance=light", b"fp.appearance=dark")
                host.STUDIO_PREFS = dark.replace(b"fp.typeScale=small", b"fp.typeScale=125%") + b"fp.reduce=on\nfp.rev=720\n"
                host.apply_studio_preferences(link.guest)
                check(link, False)
                host.STUDIO_PREFS = original + b"fp.reduce=off\nfp.rev=721\n"
                host.apply_studio_preferences(link.guest)
                check(link, True)
            finally:
                host.STUDIO_PREFS = original
        with boot() as link:
            link.command(5, APP)
            until(lambda: link.command(2).get("fg") == APP, "Reopen after reboot")
            visit_settings(link, (104, 68, 201), (228, 226, 236), 270)
            check(link, True)
            steps(link, (638, 650), .8)
            check(link, False)
            print("Appearance preference survived reboot.")
