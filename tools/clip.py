"""Generate local test patterns and synchronized AAC test pulses for the offline emulator only."""
from pathlib import Path
import subprocess

DEST = Path(__file__).resolve().parents[1] / "build/video-fixture"


def generate():
    DEST.mkdir(exist_ok=True, parents=True)
    for mode in ("mpegts", "fmp4"):
        out = DEST / mode
        out.mkdir(exist_ok=True)
        suffix = ".ts" if mode == "mpegts" else ".m4s"
        parts = ["index.m3u8", *(str(i) + suffix for i in range(4))]
        if mode == "fmp4":
            parts.append("init.mp4")
        if all((out / name).is_file() and (out / name).stat().st_mtime_ns > Path(__file__).stat().st_mtime_ns
               for name in parts):
            continue
        # A white strip and a short noise burst at +400 ms in each second.
        # Both clocks are visible to the emulator without touching host audio.
        video = ("testsrc2=size=320x180:rate=20:duration=8,"
                 "drawbox=w=320:h=16:y=0:color=black:t=fill,"
                 "drawbox=w=320:h=16:y=0:color=white:t=fill:enable='between(mod(t,1),0.39,0.53)'")
        audio = ("anoisesrc=r=48000:d=8:a=0.2:seed=1241,"
                 "volume='if(between(mod(t,1),0.39,0.48),1,0.015)':eval=frame,"
                 "aformat=channel_layouts=stereo")
        subprocess.run([
            "ffmpeg", "-hide_banner", "-v", "error", "-y",
            "-f", "lavfi", "-i", video,
            "-f", "lavfi", "-i", audio,
            "-c:v", "libx264", "-b:v", "195k", "-g", "40", "-sc_threshold", "0",
            "-c:a", "aac", "-b:a", "64k", "-f", "hls", "-hls_segment_type", mode,
            "-hls_list_size", "0", "-hls_time", "2", "-hls_segment_filename", "%d" + suffix,
            "index.m3u8",
        ], cwd=out, check=True)

    # Short additional host-only samples. Exercise portrait cropping,
    # multiple slices, mono resampling and the no-audio path.
    for name in ["mono", "silent"]:
        file = DEST / f"{name}.ts"
        if file.is_file() and file.stat().st_mtime_ns > Path(__file__).stat().st_mtime_ns:
            continue
        audio = (["-f", "lavfi", "-i", "anoisesrc=r=44100:d=1:a=0.15:seed=43",
                  "-ac", "1", "-c:a", "aac", "-b:a", "48k"] if name == "mono" else ["-an"])
        subprocess.run([
            "ffmpeg", "-hide_banner", "-v", "error", "-y",
            "-f", "lavfi", "-i", "testsrc2=size=240x426:rate=30:duration=1",
            *audio, "-c:v", "libx264", "-x264-params", "slices=3", "-f", "mpegts", file,
        ], check=True)


if __name__ == "__main__":
    generate()
