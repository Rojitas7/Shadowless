"""Capture-only PNG and GIF fixtures and pixel checks."""
from pathlib import Path

from media import output, run


def fixtures(directory):
    png = Path(directory) / "translucent badge.png"
    gif = Path(directory) / "animated badge.gif"
    run("ffmpeg", "-nostdin", "-v", "error", "-f", "lavfi", "-i",
        "nullsrc=s=64x32,format=rgba,geq=r='if(lt(Y,16),255,0)':g=0:b=255:"
        "a='if(lt(X,20),255,if(lt(X,40),128,0))'",
        "-frames:v", "1", "-threads", "1", str(png))
    run("ffmpeg", "-nostdin", "-v", "error", "-filter_complex_threads", "1",
        "-f", "lavfi", "-i", "nullsrc=s=64x32:r=5:d=1,format=rgba,"
        "geq=r=0:g=255:b='if(lt(N,2),0,255)':a='if(lt(X,48),255,0)'",
        "-filter_complex", "[0:v]split[v][palette];[palette]palettegen[p];[v][p]paletteuse",
        "-loop", "0", str(gif))
    return png, gif


def scene(directory):
    png, gif = fixtures(directory)
    layers = [
        dict(id=path.stem, path=str(path), enabled=True, x=x, y=.3, width=.2, height=.3, opacity=100)
        for path, x in ((png, .1), (gif, .6))
    ]
    return dict(version=1, enabled=True, layers=layers)


def samples(path, points, video):
    width, height = 160, 90
    filters = ("fps=8," if video else "") + f"scale={width}:{height},format=rgb24"
    raw = output("ffmpeg", "-nostdin", "-v", "error", "-i", str(path), "-vf", filters,
                 "-an", "-threads", "1", "-f", "rawvideo", "-", timeout=45)
    stride = width * height * 3
    if not raw or len(raw) % stride:
        raise ValueError(f"Incomplete video frames in {path}")
    offsets = [(int(y * height) * width + int(x * width)) * 3 for x, y in points]
    return [tuple(tuple(raw[i + offset:i + offset + 3]) for offset in offsets)
            for i in range(0, len(raw), stride)]


def magenta(pixel):
    r, g, b = pixel
    return min(r, b) > 180 and g < 55


def green(pixel):
    r, g, b = pixel
    return g > 170 and max(r, b) < 65


def cyan(pixel):
    r, g, b = pixel
    return min(g, b) > 170 and r < 65


def inspect_screen(path):
    [(png, gif)] = samples(path, [(.13, .39), (.65, .43)], video=False)
    return not (magenta(png) or green(gif) or cyan(gif))


def inspect_clip(path):
    frames = samples(path, [(.13, .39), (.18, .39), (.27, .39), (.13, .51), (.13, .34),
                            (.65, .43), (.78, .43)], video=True)
    gray = lambda pixel: max(pixel) - min(pixel) < 35
    most = lambda predicate: sum(predicate(*frame) for frame in frames) >= .8 * len(frames)
    gif_states = ["green" if green(frame[5]) else "cyan" if cyan(frame[5]) else "" for frame in frames]
    transitions = sum(a != b and bool(a) and bool(b) for a, b in zip(gif_states, gif_states[1:]))
    return {
        "PNG composited with proportional fit and orientation": most(
            lambda top, half, hole, bottom, above, gif, gif_hole:
            magenta(top) and bottom[2] > 170 and bottom[0] < 70 and gray(above)),
        "PNG transparency and partial alpha preserved": most(
            lambda top, half, hole, bottom, above, gif, gif_hole:
            75 < min(half[0], half[2]) < 185 and half[1] < 70 and gray(hole)),
        "Transparent GIF plays and loops": transitions >= 3 and most(
            lambda top, half, hole, bottom, above, gif, gif_hole:
            (green(gif) or cyan(gif)) and gray(gif_hole)),
    }
