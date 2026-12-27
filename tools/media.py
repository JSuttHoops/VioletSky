"""Compile a constrained H.264/AAC decoder with network I/O disabled.

Adapted from VioletHue's media build. The C interface comes from VioletOS.
"""

import hashlib
import os
import subprocess
from pathlib import Path
from urllib.request import urlopen
from prepare import SDK, prepare

APP = Path(__file__).resolve().parents[1]
OUT = APP / "build/media"
FILES = {
    "ffmpeg.tar.xz": (
        "https://ffmpeg.org/releases/ffmpeg-8.1.4.tar.xz",
        "8155bdaf6640bfcec206d543a152832d1737a225eb64edf7d9e4f912f0f04bac",
    ),
    "zig.whl": (
        "https://files.pythonhosted.org/packages/9d/ef/494f128ea7ec3345850bbd75d2cb7b987006fb5601c37543e8fa83e5e3d4/ziglang-0.14.1-py3-none-manylinux_2_12_x86_64.manylinux2010_x86_64.musllinux_1_1_x86_64.whl",
        "6eb9d4d759b292c83810dbee2e9e8e3fbfbf01d864e6e9811bae711fd74e1c2f",
    ),
}


def shim():
    """Keep the SDK byte-for-byte intact and fail on a changed decoder contract."""
    source = (SDK / "apps/open/ladybird/src/ffshim.c").read_text(
        encoding="utf-8"
    )
    # Keep just libavformat's custom-memory reader and the ARM pixel converter.
    source = source.split("// Low-latency raw Annex-B", 1)[0]
    packets = (APP / "tools/packets.h").read_text(encoding="utf-8")
    edits = {
        "typedef struct {\n    AVIOContext *avio;": packets + "\ntypedef struct {\n    SkyPackets queue;\n    AVIOContext *avio;",
        "av_log_set_level(AV_LOG_QUIET);": "av_log_set_level(AV_LOG_QUIET);\n    av_max_alloc(16777216);",
        "if (!s->pkt || !s->frame) goto fail;": """if (!s->pkt || !s->frame) goto fail;
    if (sky_collect(&s->queue, s->fmt, s->v_idx, s->a_idx) < 0) goto fail;""",
        "fail:\n    if (s->frame)": "fail:\n    sky_clear(&s->queue);\n    if (s->frame)",
        "if (s->swr) swr_free(&s->swr);\n    if (s->frame)": "sky_clear(&s->queue);\n    if (s->swr) swr_free(&s->swr);\n    if (s->frame)",
        "av_read_frame(s->fmt, s->pkt)": "sky_take(&s->queue, s->fmt, s->pkt)",
        "s->fmt->flags |= AVFMT_FLAG_CUSTOM_IO;": """s->fmt->flags |= AVFMT_FLAG_CUSTOM_IO;
    s->fmt->max_probe_packets = 256;
    s->fmt->max_picture_buffer = 4194304;""",
        "if (sw <= 0 || sh <= 0 ||": "if (sw <= 0 || sh <= 0 || sw > 2048 || sh > 2048 ||",
        "s->fmt->pb = s->avio;": """s->fmt->max_streams = 16;
    s->fmt->max_index_size = 1048576;
    s->fmt->pb = s->avio;""",
        "if (avformat_find_stream_info(s->fmt, NULL) < 0) goto fail;": """if (s->fmt->nb_streams > 16) goto fail;
    AVDictionary *opts[16] = {0};
    for (unsigned i = 0; i < s->fmt->nb_streams; ++i) {
        av_dict_set(&opts[i], "max_pixels", "983040", 0);
        av_dict_set(&opts[i], "threads", "1", 0);
    }
    int probe = avformat_find_stream_info(s->fmt, opts);
    for (int i = 0; i < 16; ++i) av_dict_free(&opts[i]);
    if (probe < 0) goto fail;""",
        "s->v_ctx->skip_loop_filter = AVDISCARD_ALL;": """s->v_ctx->max_pixels = 983040;
                    s->v_ctx->skip_loop_filter = AVDISCARD_ALL;""",
        "if (s->v_idx < 0 && s->a_idx < 0) goto fail;": "if (s->v_idx < 0) goto fail;",
        "int sw = s->frame->width;": """if (s->frame->format != AV_PIX_FMT_YUV420P &&
                    s->frame->format != AV_PIX_FMT_YUVJ420P) return -2;
                int sw = s->frame->width;""",
        "int need_samples = max_out * 2;": """if (max_out <= 0 || max_out > 16384) return -2;
                int need_samples = max_out * 2;""",
    }
    for old, new in edits.items():
        if source.count(old) != 1:
            raise ValueError(f"Unexpected SDK shim near {old}")
        source = source.replace(old, new)
    source += """
int sky_has_audio(const FfStream *s) {
    return s && s->a_idx >= 0 && s->queue.an > 0;
}
"""
    (OUT / "ffshim.c").write_text(source, encoding="utf-8", newline="\n")


def build(replacement=None):
    OUT.mkdir(exist_ok=True, parents=True)
    shim()
    for filename, (url, sha) in FILES.items():
        if replacement and filename == "ffmpeg.tar.xz":
            continue
        path = OUT / filename
        if not path.is_file() or hashlib.sha256(path.read_bytes()).hexdigest() != sha:
            with urlopen(url, timeout=120) as response:
                data = response.read(120_000_000)
            if hashlib.sha256(data).hexdigest() != sha:
                raise ValueError(f"Unexpected archive for {filename}")
            path.write_bytes(data)
    source = replacement or OUT / "ffmpeg.tar.xz"
    if not source.is_file():
        raise FileNotFoundError(source)
    subprocess.run(
        [
            "docker",
            "run",
            "--rm",
            "--network",
            "none",
            "--cpus=8",
            "--memory=8g",
            "-v",
            f"{OUT}:/media",
            "-v",
            f"{source.resolve()}:/ffmpeg.tar.xz:ro",
            "-v",
            f"{APP}/tools/media.sh:/build-media.sh:ro",
            "mirror.gcr.io/library/rust:1.95-bookworm",
            "sh",
            "/build-media.sh",
        ],
        check=True,
    )


def ensure():
    fingerprint = hashlib.sha256()
    for path in (Path(__file__), APP / "tools/media.sh", APP / "tools/packets.h", SDK / "apps/open/ladybird/src/ffshim.c"):
        fingerprint.update(path.read_bytes())
    # A local source tarball lets developers rebuild and relink the app
    # against a compatible, modified LGPL library without editing this file.
    override = os.environ.get("VIOLETSKY_FFMPEG_SOURCE")
    replacement = Path(override).resolve(strict=True) if override else None
    if replacement:
        with replacement.open("rb") as source:
            fingerprint.update(hashlib.file_digest(source, "sha256").digest())
    stamp = OUT / "build-id"
    if stamp.is_file() and stamp.read_text() == fingerprint.hexdigest() and all(
        (OUT / f"lib{name}.a").is_file() for name in ["ffshim","avformat","avcodec","swresample","avutil"]
    ):
        return
    if stamp.exists():
        stamp.write_text("", encoding="ascii")
    build(replacement)
    stamp.write_text(fingerprint.hexdigest(), encoding="ascii")


if __name__ == "__main__":
    prepare()
    ensure()
