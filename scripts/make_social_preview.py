"""Render the 1280x640 social preview of freqveil (docs/assets/social-preview.png).

Usage: python3 scripts/make_social_preview.py samples/guitar_chords.wav docs/assets/social-preview.png

The terminal lines are copied verbatim from a real run of `freqveil analyze`,
`encode` and `decode` on samples/guitar_chords.wav (update them if the output
changes). The waveform is the real start of that file. Needs Pillow and the
Fira Code and DejaVu fonts (Debian packages fonts-firacode, fonts-dejavu).
"""

import struct
import sys
import wave

from PIL import Image, ImageDraw, ImageFont

WAV, OUT = sys.argv[1], sys.argv[2]
W, H = 1280, 640
FONT_DIR = "/usr/share/fonts/truetype/"
mono = ImageFont.truetype(FONT_DIR + "firacode/FiraCode-Regular.ttf", 17)
mono_bold = ImageFont.truetype(FONT_DIR + "firacode/FiraCode-Bold.ttf", 17)
title_font = ImageFont.truetype(FONT_DIR + "firacode/FiraCode-Bold.ttf", 68)
tag_font = ImageFont.truetype(FONT_DIR + "dejavu/DejaVuSans.ttf", 25)
small = ImageFont.truetype(FONT_DIR + "dejavu/DejaVuSans.ttf", 15)

BG_TOP, BG_BOTTOM = (13, 17, 28), (22, 27, 44)
ACCENT = (94, 234, 212)      # teal
PAYLOAD = (250, 204, 21)     # amber
TEXT = (230, 237, 243)
MUTED = (139, 148, 158)
OK = (126, 231, 135)

img = Image.new("RGB", (W, H))
draw = ImageDraw.Draw(img)
for y in range(H):
    t = y / (H - 1)
    draw.line([(0, y), (W, y)], fill=tuple(int(a + (b - a) * t) for a, b in zip(BG_TOP, BG_BOTTOM)))

# Title and tagline.
draw.text((56, 44), "freqveil", font=title_font, fill=TEXT)
draw.text((60, 132), "Hide encrypted data in WAV audio", font=tag_font, fill=ACCENT)
draw.text((60, 170), "AES-256-GCM · Argon2id · QIM in DCT coefficients · Rust", font=small, fill=MUTED)

# Waveform: min/max envelope of the first 8192 frames (186 ms) of the left
# channel. The first 448 frames (7 blocks of 64) carry the 832-bit payload of
# the encode shown below.
FRAMES = 8192
with wave.open(WAV, "rb") as wav:
    channels = wav.getnchannels()
    raw = wav.readframes(FRAMES)
left = [struct.unpack_from("<h", raw, 2 * channels * i)[0] for i in range(FRAMES)]
peak = max(1, max(abs(v) for v in left))
box_x, box_y, box_w, box_h = 700, 40, 524, 150
mid = box_y + box_h / 2
payload_frames = 7 * 64
per_px = FRAMES / box_w
payload_px = payload_frames / per_px
draw.rectangle([box_x, box_y, box_x + payload_px, box_y + box_h], fill=(58, 49, 20))
draw.line([(box_x, mid), (box_x + box_w, mid)], fill=(40, 48, 66), width=1)
for px in range(box_w):
    seg = left[int(px * per_px): int((px + 1) * per_px)] or [0]
    top = mid - max(seg) / peak * (box_h / 2 - 4)
    bottom = mid - min(seg) / peak * (box_h / 2 - 4)
    colour = PAYLOAD if px < payload_px else ACCENT
    draw.line([(box_x + px, top), (box_x + px, max(bottom, top + 1))], fill=colour, width=1)
draw.text((box_x, box_y + box_h + 8), "payload: first 10 ms (7 DCT blocks per channel)", font=small, fill=PAYLOAD)
draw.text((box_x + box_w, box_y + box_h + 8), "186 ms shown", font=small, fill=MUTED, anchor="ra")

# Terminal window.
tx, ty, tw, th = 56, 232, W - 112, 370
draw.rounded_rectangle([tx, ty, tx + tw, ty + th], radius=14, fill=(9, 12, 20), outline=(48, 54, 61))
draw.rounded_rectangle([tx, ty, tx + tw, ty + 34], radius=14, fill=(22, 27, 34))
draw.rectangle([tx, ty + 20, tx + tw, ty + 34], fill=(22, 27, 34))
for i, colour in enumerate([(255, 95, 86), (255, 189, 46), (39, 201, 63)]):
    draw.ellipse([tx + 18 + i * 22, ty + 11, tx + 30 + i * 22, ty + 23], fill=colour)

# Lines copied verbatim from the real run (a selection of each output).
lines = [
    ("cmd", "freqveil analyze -i guitar_chords.wav"),
    ("out", "complete blocks: 8298 per channel x 2 channel(s)"),
    ("out", "net user data: 130601 bytes (127.54 KiB)"),
    ("cmd", 'freqveil encode -i guitar_chords.wav -o secret.wav --message "Meet at 10pm" --password-stdin'),
    ("out", "encoded 12 bytes of user data (832 embedded bits, 1045548 available) into secret.wav"),
    ("ok", "verified: payload extracted from the written PCM samples"),
    ("cmd", "freqveil decode -i secret.wav -o message.txt --password-stdin"),
    ("out", "decoded 12 bytes (format v2) to message.txt"),
    ("cmd", "cat message.txt"),
    ("msg", "Meet at 10pm"),
]
y = ty + 52
for kind, text in lines:
    if kind == "cmd":
        draw.text((tx + 22, y), "$", font=mono_bold, fill=OK)
        draw.text((tx + 44, y), text, font=mono_bold, fill=TEXT)
        y += 30
    else:
        colour = {"out": MUTED, "ok": OK, "msg": PAYLOAD}[kind]
        draw.text((tx + 44, y), text, font=mono, fill=colour)
        y += 27
    if kind in ("out", "ok", "msg") and lines.index((kind, text)) + 1 < len(lines) and lines[lines.index((kind, text)) + 1][0] == "cmd":
        y += 6

img.save(OUT, optimize=True)
print(OUT, img.size, "last text line at y =", y)
