"""Optional PC browser for a running VioletSky emulator sign-in.

Run from the local VioletOS development workspace. Only the one-time browser
handoff crosses the vdev link. PKCE, DPoP and tokens stay inside VioletSky.
"""
import argparse
import base64
import http.server
from pathlib import Path
import sys
import time
from urllib.parse import urlsplit, parse_qs
import webbrowser

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT.parent.parent))
from vdev.rpc import request


def packet():
    if request("status")["guest"].get("fg") != "violetsky":
        raise ValueError("Open VioletSky and choose Computer browser first.")
    try:
        reply = request("pull", path="violetsky.signin")
    except RuntimeError:
        raise ValueError("Start a computer sign-in in VioletSky first.") from None
    data = base64.b64decode(reply["data"], validate=True).decode("ascii")
    first, _, url = data.partition("\n")
    if not first.isdecimal() or not 49152 <= int(first) <= 65535:
        raise ValueError("Invalid local sign-in port.")
    if len(url) > 8192 or any(ord(c) < 33 or ord(c) > 126 for c in url):
        raise ValueError("Invalid authorization request.")
    parsed = urlsplit(url)
    query = parse_qs(parsed.query, keep_blank_values=True, strict_parsing=True)
    if (parsed.scheme, parsed.netloc, parsed.path, parsed.fragment) != (
        "https", "bsky.social", "/oauth/authorize", ""
    ) or set(query) != {"client_id", "request_uri"} or not query["client_id"][0].startswith("http://localhost?"):
        raise ValueError("Unexpected authorization server.")
    if len(query["client_id"]) != 1 or len(query["request_uri"]) != 1 or not query["request_uri"][0]:
        raise ValueError("Invalid authorization request.")
    client = urlsplit(query["client_id"][0])
    fields = parse_qs(client.query, keep_blank_values=True, strict_parsing=True)
    if (client.scheme, client.netloc, client.path, client.fragment) != ("http", "localhost", "", ""):
        raise ValueError("Unexpected client identity.")
    if (set(fields) != {"redirect_uri", "scope"}
            or fields["redirect_uri"] != ["http://127.0.0.1/callback"]
            or fields["scope"] not in (["atproto transition:generic"],
                                        ["atproto transition:generic transition:chat.bsky"])):
        raise ValueError("Unexpected redirect or permissions.")
    return int(first), url


class Local(http.server.BaseHTTPRequestHandler):
    timeout = 4

    def log_message(self, *args):
        pass  # Never log a callback URL.

    def do_GET(self):
        target = self.path
        if self.headers.get_all("Host") != [f"127.0.0.1:{self.server.server_port}"]:
            self.send_error(400)
            return
        if target == "/":
            self.send_response(302)
            self.send_header("Location", self.server.authorization)
            self.send_header("Cache-Control", "no-store")
            self.send_header("Referrer-Policy", "no-referrer")
            self.end_headers()
            return
        if (not target.startswith("/callback?") or len(target) > 8192
                or "#" in target or not target.isascii()):
            self.send_error(404)
            return
        params = parse_qs(urlsplit(target).query, keep_blank_values=True)
        if (params.get("iss") != ["https://bsky.social"] or len(params.get("state", [])) != 1
                or not params["state"][0] or ("code" in params) == ("error" in params)
                or any(len(params[k]) != 1 or not params[k][0] for k in ("code", "error") if k in params)):
            self.send_error(400)
            return
        try:
            if packet() != (self.server.server_port, self.server.authorization):
                raise ValueError("The app is no longer waiting.")
            request("push", path="violetsky.return", data=base64.b64encode(target.encode("ascii")).decode())
        except Exception:
            self.send_error(409, "Restart sign-in in the emulator.")
            return
        self.server.done = True
        content = b"Return to VioletSky to finish signing in. You can close this tab."
        self.send_response(200)
        self.send_header("Content-Type", "text/plain; charset=utf-8")
        self.send_header("Content-Security-Policy", "default-src 'none'; frame-ancestors 'none'")
        self.send_header("Cache-Control", "no-store")
        self.send_header("Referrer-Policy", "no-referrer")
        self.send_header("Content-Length", str(len(content)))
        self.end_headers()
        self.wfile.write(content)


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--manual", action="store_true", help="Print only the local address")
    args = cli.parse_args()
    port, url = packet()
    with http.server.HTTPServer(("127.0.0.1", port), Local) as server:
        server.authorization = url
        server.done = False
        server.timeout = 0.5
        address = f"http://127.0.0.1:{port}/"
        print(f"Open {address} in this computer's browser.", flush=True)
        if not args.manual:
            webbrowser.open(address)
        deadline = time.monotonic() + 300
        while not server.done and time.monotonic() < deadline:
            server.handle_request()
        if not server.done:
            raise SystemExit("The sign-in window closed. Start again in VioletSky.")
        print("Browser returned to VioletSky.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, RuntimeError):
        raise SystemExit("Could not start the local handoff. Start a fresh computer sign-in in VioletSky.") from None
