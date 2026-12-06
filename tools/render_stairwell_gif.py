#!/usr/bin/env python3
"""Render the 8-bit stairwell intro (rust/src/spiral_intro.rs) to an animated GIF.

Usage (from the repo root):
    python3 -I tools/render_stairwell_gif.py [rust/src/spiral_intro.rs] [assets/readme/stairwell.gif]

The sprites are read straight from spiral_intro.rs, and the wall, steps, pillar and lantern
lighting mirror its `build_scene()` / `render_frame()`, so the GIF matches the game. If you change
the layout constants or colours there, update the matching values below. Pure standard library:
includes a small GIF89a writer (LZW) that verifies its own output by decoding it again.
"""
import math
import re
import struct
import sys

W, H = 192, 108
STEP_W, RISE, X0, Y0, STEP_COUNT = 20, 5, -40, 30, 14
PILLAR_X = W - 22
SCALE = 4            # output pixels per game pixel
FRAMES = 20
FRAME_SECS = 0.07    # 70 ms per frame

OUTLINE = (0.07, 0.05, 0.07)
SKIN = (0.92, 0.72, 0.57)
LENS = (0.68, 0.86, 1.0)
WHITE = (0.92, 0.93, 0.96)
COMMON = {
    "K": OUTLINE, "S": SKIN, "s": (0.74, 0.52, 0.40), "W": (0.98, 0.98, 0.96),
    "B": (0.06, 0.05, 0.08), "M": (0.55, 0.18, 0.18),
}


def stan_color(c, x, y):
    if c == "P":
        a, b = (x // 2) % 2 == 0, (y // 2) % 2 == 0
        if a and b:
            return (0.80, 0.09, 0.11)
        if not a and not b:
            return (0.07, 0.05, 0.06)
        return (0.46, 0.05, 0.07)
    return {"H": (0.42, 0.25, 0.13), "Z": (0.22, 0.22, 0.25), "C": (0.09, 0.09, 0.10),
            "D": (0.12, 0.12, 0.14), "O": (0.48, 0.48, 0.50)}.get(c)


PALETTES = {
    "TJ": {"H": (0.20, 0.13, 0.09), "G": (0.08, 0.08, 0.10), "L": LENS, "C": (0.86, 0.90, 0.96),
           "T": (0.20, 0.31, 0.47), "J": (0.15, 0.16, 0.21), "D": (0.28, 0.21, 0.17), "A": WHITE},
    "NATE": {"N": (0.09, 0.16, 0.38), "w": WHITE, "G": (0.08, 0.08, 0.10), "L": LENS,
             "R": (0.30, 0.18, 0.10), "J": (0.15, 0.26, 0.48), "E": (0.18, 0.25, 0.42)},
    "GLENN": {"H": (0.05, 0.05, 0.06), "T": (0.11, 0.11, 0.15), "J": (0.18, 0.20, 0.27),
              "R": (0.92, 0.18, 0.22)},
    "DEREK": {"H": (0.22, 0.15, 0.10), "R": (0.16, 0.11, 0.08), "T": (0.30, 0.31, 0.35),
              "D": (0.18, 0.19, 0.22), "L": (0.80, 0.82, 0.86), "J": (0.14, 0.17, 0.26),
              "X": (0.08, 0.08, 0.09)},
}
BAYER = [[0, 8, 2, 10], [12, 4, 14, 6], [3, 11, 1, 9], [15, 7, 13, 5]]


def sprite(src, name):
    m = re.search(r"const " + name + r": \[&str; \d+\] = \[(.*?)\];", src, re.S)
    if not m:
        sys.exit(f"sprite {name} not found in spiral_intro.rs")
    return re.findall(r'"([^"]*)"', m.group(1))


def h2(a, b):
    m = 0xFFFFFFFF
    h = ((a * 374761393) & m) ^ ((b * 668265263) & m)
    h = ((h ^ (h >> 13)) * 1274126177) & m
    return h ^ (h >> 16)


def build_scene(src):
    base = [[(0.10, 0.07, 0.04)] * W for _ in range(H)]

    def put(x, y, c):
        if 0 <= x < W and 0 <= y < H:
            base[y][x] = c

    golds = [(0.80, 0.62, 0.26), (0.72, 0.54, 0.21), (0.86, 0.70, 0.32), (0.66, 0.50, 0.20), (0.76, 0.58, 0.24)]
    mortar = (0.17, 0.11, 0.06)
    moss = [(0.24, 0.44, 0.15), (0.36, 0.56, 0.19), (0.48, 0.62, 0.22)]
    for y in range(H):
        row = y // 8
        off = 0 if row % 2 == 0 else 8
        for x in range(W):
            bx, lx, ly = (x + off) // 16, (x + off) % 16, y % 8
            if lx == 15 or ly == 7:
                put(x, y, mortar)
                continue
            h = h2(bx, row)
            c = golds[h % 5]
            sh = 0.16 if (ly == 0 or lx == 0) else -0.18 if (ly == 6 or lx == 14) else -0.08 if h2(x, y) % 9 == 0 else 0
            c = tuple(min(1, max(0, v + sh * v)) for v in c)
            if h % 100 < 14 and ly < 2 + h2(x, row) % 4:
                c = moss[h2(x, y) % 3]
            put(x, y, c)
    for k in range(30):
        h = h2(k, 77)
        x, y0, ln = h % W, (h // 7) % (H - 30), 3 + h % 11
        for dy in range(ln):
            put(x, y0 + dy, moss[2] if dy == ln - 1 else moss[dy % 2])
    for y in range(8):
        for x in range(W):
            put(x, y, OUTLINE if y == 7 else (0.30, 0.22, 0.12) if ((x // 10) + y // 4) % 2 == 0 else (0.24, 0.17, 0.09))
    for k in range(16):
        h = h2(k, 5)
        for dy in range(2 + h % 6):
            put(h % W, 8 + dy, moss[k % 3])
    for i in range(STEP_COUNT):
        x0, top = X0 + i * STEP_W, Y0 + i * RISE
        for x in range(x0, x0 + STEP_W):
            for y in range(top, H):
                ly = y - top
                if ly == 0:
                    c = (0.70, 0.60, 0.42)
                elif ly == 1:
                    c = (0.56, 0.47, 0.33)
                elif x == x0 + STEP_W - 1 or ly % 6 == 0 or ((x - x0) % 12 == 0 and ly % 12 < 6):
                    c = (0.28, 0.22, 0.16)
                else:
                    c = (0.40, 0.33, 0.25)
                put(x, y, c)
            put(x, top - 1, OUTLINE)
        if h2(i, 3) % 3 == 0:
            for x in range(x0 + 2, x0 + 6):
                put(x, top - 1, moss[1])
    for y in range(H):
        for x in range(PILLAR_X, W):
            lx, course = x - PILLAR_X, (y // 6) % 2
            if lx == 0:
                c = OUTLINE
            elif y % 6 == 5 or (lx + course * 4) % 8 == 0:
                c = (0.20, 0.14, 0.08)
            elif lx < 6:
                c = (0.62, 0.47, 0.20)
            elif lx < 16:
                c = (0.50, 0.37, 0.16)
            else:
                c = (0.34, 0.25, 0.11)
            put(x, y, c)

    def blit(rows, step, color):
        feet = Y0 + step * RISE
        left = X0 + step * STEP_W + STEP_W // 2 - 8
        top = feet - len(rows)
        for sy, r in enumerate(rows):
            for sx, ch in enumerate(r):
                if ch == ".":
                    continue
                x, y = left + sx, top + sy
                c = COMMON.get(ch) or color(ch, max(0, x), max(0, y))
                if c:
                    put(x, y, c)
        return left, top

    pal = lambda name: (lambda c, x, y: PALETTES[name].get(c))
    blit(sprite(src, "DEREK"), 5, pal("DEREK"))
    blit(sprite(src, "GLENN"), 6, pal("GLENN"))
    blit(sprite(src, "NATE"), 7, pal("NATE"))
    blit(sprite(src, "TJ"), 8, pal("TJ"))
    sl, st = blit(sprite(src, "STAN"), 9, stan_color)
    for dx in range(13, 16):
        put(sl + dx, st + 15, SKIN)
    origin = (sl + 15, st + 15)
    light = (origin[0] + 2.5, origin[1] + 4.0)
    return base, origin, light, sprite(src, "LANTERN")


def render_frame(base, origin, light, lantern, t):
    flicker = 1.0 + math.sin(t * 11.0) * 0.05 + math.sin(t * 23.7) * 0.035 + math.sin(t * 5.3) * 0.04
    radius = 118.0 * (0.97 + 0.03 * flicker)
    lx, ly = light
    out = [[(0, 0, 0)] * W for _ in range(H)]
    for y in range(H):
        for x in range(W):
            d = math.hypot(x - lx, (y - ly) * 1.15)
            fall = max(0.0, min(1.0, 1.0 - d / radius)) ** 1.3
            raw = 0.40 + 1.05 * fall * flicker
            lit = max(0.0, round(raw * 6 + BAYER[y % 4][x % 4] / 16.0 - 0.5) / 6)
            glow = fall ** 3 * flicker
            b = base[y][x]
            warm = (1.0, 0.86 + 0.14 * (1 - fall), 0.62 + 0.38 * (1 - fall))
            halo = (0.28, 0.17, 0.05)
            out[y][x] = tuple(int(min(1, max(0, b[c] * lit * warm[c] + halo[c] * glow)) * 255) for c in range(3))
    hot = math.sin(t * 17.0) > 0.0
    for sy, r in enumerate(lantern):
        for sx, ch in enumerate(r):
            c = {"K": (0.10, 0.07, 0.05), "Y": (1.0, 0.80 + 0.06 * flicker, 0.40),
                 "F": (1.0, 0.97, 0.78) if hot else (1.0, 0.70, 0.28)}.get(ch)
            if c:
                x, y = origin[0] + sx, origin[1] + sy
                if 0 <= x < W and 0 <= y < H:
                    out[y][x] = tuple(int(min(1, v) * 255) for v in c)
    return out


# --- GIF89a writer ---

def build_palette(frames):
    """Median-cut down to 256 colours (weighted by pixel count), so rare but important colours
    such as Stan's red plaid get their own palette entries instead of snapping to wall gold."""
    counts = {}
    for f in frames:
        for row in f:
            for c in row:
                counts[c] = counts.get(c, 0) + 1
    colors = list(counts)
    if len(colors) <= 256:
        return colors, {c: i for i, c in enumerate(colors)}
    boxes = [colors]
    while len(boxes) < 256:
        # Split the box with the widest colour range
        def spread(bx):
            return max(max(c[k] for c in bx) - min(c[k] for c in bx) for k in range(3))
        bi = max(range(len(boxes)), key=lambda i: spread(boxes[i]) if len(boxes[i]) > 1 else -1)
        bx = boxes[bi]
        if len(bx) < 2:
            break
        ch = max(range(3), key=lambda k: max(c[k] for c in bx) - min(c[k] for c in bx))
        bx.sort(key=lambda c: c[ch])
        total = sum(counts[c] for c in bx)
        acc, cut = 0, 1
        for i, c in enumerate(bx):
            acc += counts[c]
            if acc >= total / 2:
                cut = min(max(i + 1, 1), len(bx) - 1)
                break
        boxes[bi:bi + 1] = [bx[:cut], bx[cut:]]
    palette, index = [], {}
    for bx in boxes:
        n = sum(counts[c] for c in bx)
        avg = tuple(round(sum(c[k] * counts[c] for c in bx) / n) for k in range(3))
        for c in bx:
            index[c] = len(palette)
        palette.append(avg)
    return palette, index


def lzw(indices, min_size=8):
    clear, eoi = 1 << min_size, (1 << min_size) + 1
    out, acc, nbits = bytearray(), 0, 0
    size = min_size + 1

    def emit(code):
        nonlocal acc, nbits
        acc |= code << nbits
        nbits += size
        while nbits >= 8:
            out.append(acc & 0xFF)
            acc >>= 8
            nbits -= 8

    table = {bytes([i]): i for i in range(clear)}
    nxt = eoi + 1
    emit(clear)
    w = b""
    for k in indices:
        wk = w + bytes([k])
        if wk in table:
            w = wk
            continue
        emit(table[w])
        if nxt < 4096:
            table[wk] = nxt
            nxt += 1
            if nxt > (1 << size) and size < 12:
                size += 1
        else:
            emit(clear)
            table = {bytes([i]): i for i in range(clear)}
            nxt = eoi + 1
            size = min_size + 1
        w = bytes([k])
    if w:
        emit(table[w])
    emit(eoi)
    if nbits:
        out.append(acc & 0xFF)
    return bytes(out)


def unlzw(data, min_size=8):
    """Reference decoder, used to verify the encoder."""
    clear, eoi = 1 << min_size, (1 << min_size) + 1
    pos, acc, nbits, size = 0, 0, 0, min_size + 1
    table = [bytes([i]) for i in range(clear)] + [b"", b""]
    out, prev = bytearray(), None
    while True:
        while nbits < size:
            acc |= data[pos] << nbits
            pos += 1
            nbits += 8
        code = acc & ((1 << size) - 1)
        acc >>= size
        nbits -= size
        if code == clear:
            table = [bytes([i]) for i in range(clear)] + [b"", b""]
            size, prev = min_size + 1, None
            continue
        if code == eoi:
            return bytes(out)
        if code < len(table):
            entry = table[code]
            if prev is not None:
                table.append(prev + entry[:1])
        else:
            entry = prev + prev[:1]
            table.append(entry)
        out += entry
        prev = entry
        if len(table) >= (1 << size) and size < 12:
            size += 1


def write_gif(path, frames, delay_cs):
    palette, index = build_palette(frames)
    h, w = len(frames[0]), len(frames[0][0])
    pal = bytearray()
    for c in palette:
        pal += bytes(c)
    pal += bytes(3 * (256 - len(palette)))
    gif = bytearray(b"GIF89a" + struct.pack("<HHBBB", w * SCALE, h * SCALE, 0xF7, 0, 0) + pal)
    gif += b"\x21\xFF\x0BNETSCAPE2.0\x03\x01\x00\x00\x00"  # loop forever
    for f in frames:
        idx = bytearray()
        for y in range(h * SCALE):
            row = f[y // SCALE]
            for x in range(w * SCALE):
                idx.append(index[row[x // SCALE]])
        data = lzw(idx)
        assert unlzw(data) == bytes(idx), "LZW round-trip failed"
        gif += b"\x21\xF9\x04\x04" + struct.pack("<H", delay_cs) + b"\x00\x00"
        gif += b"\x2C" + struct.pack("<HHHHB", 0, 0, w * SCALE, h * SCALE, 0) + b"\x08"
        for i in range(0, len(data), 255):
            chunk = data[i:i + 255]
            gif += bytes([len(chunk)]) + chunk
        gif += b"\x00"
    gif += b"\x3B"
    with open(path, "wb") as fh:
        fh.write(gif)
    return len(palette), len(gif)


def main():
    src_path = sys.argv[1] if len(sys.argv) > 1 else "rust/src/spiral_intro.rs"
    out_path = sys.argv[2] if len(sys.argv) > 2 else "assets/readme/stairwell.gif"
    src = open(src_path, encoding="utf-8").read()
    base, origin, light, lantern = build_scene(src)
    frames = [render_frame(base, origin, light, lantern, i * FRAME_SECS) for i in range(FRAMES)]
    colors, size = write_gif(out_path, frames, round(FRAME_SECS * 100))
    print(f"wrote {out_path}: {W * SCALE}x{H * SCALE}, {FRAMES} frames, {colors} colours, {size // 1024} KB")


if __name__ == "__main__":
    main()
