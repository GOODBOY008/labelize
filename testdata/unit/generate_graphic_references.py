"""Rebuild the graphic micro-labels and independent dot masks with Pillow.

No Labelize binary, font, external service or existing reference is used.
The literal rows below describe the ink on paper. The jobs exercise several
different transports for that same artwork. See docs/TEST_CORPUS.md.
"""

from io import BytesIO
from pathlib import Path
from struct import pack_into

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent
PAPER = (812, 1624)
TAG = (
    ".........##....",
    ".###########...",
    ".#.........##..",
    ".#.#####....##.",
    ".#.........#..#",
    ".#.###......##.",
    ".#.........##..",
    ".###########...",
    "...............",
)


def save(name, job, mask):
    language = name.split("_")[0]
    (ROOT / f"{name}.{language}").write_bytes(job)
    mask.convert("L").save(ROOT / f"{name}.png")


def tag():
    image = Image.new("L", (15, 9), 255)
    image.putdata([0 if c == "#" else 255 for row in TAG for c in row])
    return image.resize((45, 27), Image.Resampling.NEAREST)


def stamp(page, art, x, y):
    page.paste(0, (x, y, x + art.width, y + art.height), art.point(lambda p: 255 - p))


def encoded(format_name):
    image = tag()
    buf = BytesIO()
    if format_name == "PNG":
        # Fully transparent black must leave the paper alone.
        image = image.convert("RGBA")
        image.putpixel((0, 0), (0, 0, 0, 0))
    else:
        image = image.convert("1")
    image.save(buf, format_name)
    return buf.getvalue()


def pcx():
    # 45 dots, padded to a six-byte plane, with white at palette index 0.
    header = bytearray(128)
    pack_into("<4B4H2H", header, 0, 10, 5, 1, 1, 0, 0, 44, 26, 203, 203)
    header[16:19] = b"\xff" * 3
    pack_into("<BHH", header, 65, 1, 6, 1)
    trap = b"\r\nPRINT 3\nP1\nN\n\x00\x02L\rE\r"
    header[80:80 + len(trap)] = trap
    # Literal RLE packets, escaping every byte in the 0xC0..0xFF range.
    # Inverted padding contains set bits and must never become extra ink.
    for b in tag().convert("1").tobytes():
        if b < 64:
            header.append(0xC1)
        header.append(255 - b)
    return bytes(header)


def tspl():
    page = Image.new("L", (152, 64), 255)
    job = b"SIZE 152 dot,64 dot\nDIRECTION 1\nCLS\n"
    # The source paints x=8..15 and 24..31 on top of a 16-dot black bar.
    # Expected spans are written explicitly for overwrite, OR, then XOR.
    for mode, spans in enumerate([[(8, 16), (24, 32)], [(0, 16), (24, 32)], [(0, 8), (24, 32)]]):
        x = 12 + 48 * mode
        job += f"BAR {x},8,16,48\nBITMAP {x},16,4,32,{mode},".encode()
        job += bytes.fromhex("FF00FF00") * 32 + b"\n"
        for top in (8, 48):
            page.paste(0, (x, top, x + 16, top + 8))
        for left, right in spans:
            page.paste(0, (x + left, 16, x + right, 48))
    save("tspl_graphic_modes", job + b"PRINT 1\n", page)

    job = b"""SIZE 160 dot,96 dot
DIRECTION 1,1
CLS
REFERENCE 4,4
BOX 144,80,4,4,3
BAR 14,14,44,54
ERASE 24,24,24,12
DIAGONAL 125,65,79,19,4
DIAGONAL 125,19,79,65,4
DIAGONAL 68,70,68,12,2
PRINT 1
"""
    page = Image.new("L", (160, 96), 255)
    pen = ImageDraw.Draw(page)
    pen.rectangle((8, 8, 147, 83), outline=0, width=3)
    pen.rectangle((18, 18, 61, 71), fill=0)
    pen.rectangle((28, 28, 51, 39), fill=255)
    pen.rectangle((72, 16, 73, 74), fill=0)
    for row in range(47):
        for x in (83 + row, 129 - row):
            pen.line((x, 23 + row, x + 3, 23 + row), 0)
    save("tspl_graphic_mirror", job, page.transpose(Image.Transpose.FLIP_LEFT_RIGHT))

    page = Image.new("L", (194, 76), 255)
    job = b""
    for ext, blob in [("BMP", encoded("BMP")), ("PNG", encoded("PNG")), ("PCX", pcx())]:
        job += f'DOWNLOAD F,"Shelf.{ext}",{len(blob)},'.encode() + blob + b"\r\n"
    job += b"SIZE 194 dot,76 dot\r\nCLS\r\nREFERENCE 4,2\r\n"
    for i, ext in enumerate(["BMP", "PNG", "PCX"]):
        job += f'PUT{ext} {8+62*i},6,"Shelf.{ext}"\r\n'.encode()
        stamp(page, tag(), 12 + 62 * i, 8)
    job += b'PUTPCX -16,40,"Shelf.PCX"\r\nPUTPNG 159,40,"Shelf.PNG"\r\n'
    stamp(page, tag(), -12, 42)
    stamp(page, tag(), 163, 42)
    save("tspl_graphic_files", job + b"PRINT 1\r\n", page)


def epl():
    page = Image.new("L", PAPER, 255)
    art = pcx()
    mono = encoded("PCX")  # Pillow writes a one-plane PCX without a palette.
    job = f'GM"TAG"{len(art)}\r\n'.encode() + art + b"\r\n"
    job += f'GM"MONO"{len(mono)}\r'.encode() + mono + b"\r\nN\r\nR8,12\r\n"
    for x, y in [(8, 12), (64, 12), (120, 12), (-26, 48), (776, 48)]:
        name = "MONO" if x == 64 else "TAG"
        job += f'GG{x},{y},"{name}"\r\n'.encode()
        stamp(page, tag(), x + 8, y + 12)
    job += b"LO8,44,160,2\r\nP1\r\n"
    page.paste(0, (16, 56, 176, 58))
    save("epl_graphic_files", job, page)

    job = b"""N
R12,8
X152,88,3,4,4
LS20,24,5,86,24
LS20,68,5,20,24
LS63,68,5,63,24
LS100,32,8,100,32
LO112,16,24,64
LW118,24,12,48
LE96,52,46,8
P1
"""
    page = Image.new("L", PAPER, 255)
    pen = ImageDraw.Draw(page)
    pen.rectangle((16, 12, 163, 95), outline=0, width=3)
    for bounds in [(32, 32, 98, 36), (32, 32, 36, 76), (75, 32, 79, 76),
                   (112, 40, 119, 47), (124, 24, 147, 87)]:
        pen.rectangle(bounds, fill=0)
    pen.rectangle((130, 32, 141, 79), fill=255)
    for y in range(60, 68):
        for x in range(108, 154):
            page.putpixel((x, y), 255 - page.getpixel((x, y)))
    save("epl_graphic_axes", job, page)


def cpcl():
    header = b"! 0 203 203 128 1\nPAGE-WIDTH 240\n"
    job = header + b"""BOX 6 6 233 122 2
LEFT
LINE 16 88 16 111 5
CENTER 16
L 32 111 32 88 5
RIGHT 16
LINE 48 88 48 111 5
LEFT
L 70 18 123 18 3
CENTER 220
L 123 40 70 40 3
RIGHT 220
L 70 62 123 62 3
LEFT
LINE 70 84 219 84 27
IMAGE XOR
LINE 80 90 109 90 15
IMAGE OR
IL 128 90 157 90 15
RL 176 90 205 90 15
PRINT
"""
    page = Image.new("L", (240, 128), 255)
    pen = ImageDraw.Draw(page)
    pen.rectangle((6, 6, 233, 121), outline=0, width=3)
    for x, y in [(16, 88), (32, 52), (48, 16)]:
        pen.rectangle((x, y, x + 5, y + 23), fill=0)
    for x, y in [(70, 18), (118, 40), (166, 62)]:
        pen.rectangle((x, y, x + 53, y + 3), fill=0)
    pen.rectangle((70, 84, 219, 111), fill=0)
    for x in [80, 128, 176]:
        pen.rectangle((x, 90, x + 29, 105), fill=255)
    save("cpcl_graphic_axes", job, page)

    job = header + b"""CENTER 224
BOX 16 8 79 48 3
RIGHT 224
BOX 16 8 79 48 3
L 0 62 159 62 5
LEFT
BOX 72 48 8 8 3
LINE 8 82 223 82 33
IMAGE XOR
LINE 20 88 54 88 21
PATTERN 50
L 91 88 126 88 21
IMAGE OR
RL 176 88 211 88 21
PRINT
"""
    page = Image.new("L", (240, 128), 255)
    pen = ImageDraw.Draw(page)
    # The reversed pair 72..8 spans 65 dots including both endpoints.
    for left, right in [(8, 72), (88, 151), (160, 223)]:
        pen.rectangle((left, 8, right, 47), outline=0, width=4)
    pen.rectangle((64, 62, 223, 67), fill=0)
    pen.rectangle((8, 82, 223, 115), fill=0)
    for l, r in [(20, 54), (91, 126), (176, 211)]:
        pen.rectangle((l, 88, r, 109), fill=255)
    save("cpcl_graphic_layout", job, page)

    page = Image.new("L", (240, 128), 255)
    job = header
    for i, p in enumerate([50, 101, 102, 105, 106]):
        x = 8 + i * 46
        job += f"PATTERN {p}\nBOX {x} 17 {x+39} 113 19\n".encode()
        for y in range(16, 112):
            for col in range(x, x + 40):
                a, b = col % 8, y % 8
                marks = [(col + y) % 2 == 1, b < 2, a < 2,
                         a < 2 or b < 2, a == b or a + b == 7]
                if marks[i]:
                    page.putpixel((col, y), 0)
    save("cpcl_graphic_patterns", job + b"PRINT\n", page)

    # Packed wide image includes three genuine paper bits at the end of
    # every row. Include CR, LF and a NUL in the binary marker that follows.
    wide = Image.new("1", (48, 27), 0)
    wide.paste(tag().point(lambda v: 255 - v), (0, 0))
    ink = wide.tobytes()
    job = header
    page = Image.new("L", (240, 128), 255)
    for name, x in [("EG", 10), ("CG", 67), ("VEG", 140), ("VCOMPRESSED-GRAPHICS", 195)]:
        data = ink.hex().upper().encode() if "E" in name[:2] else ink
        anchor = 74 if name.startswith("V") else 26
        job += f"{name} 6 27 {x} {anchor} ".encode() + data + b"\r\n"
        if name.startswith("V"):
            stamp(page, tag().transpose(Image.Transpose.ROTATE_90), x, 29)
        else:
            stamp(page, tag(), x, 26)
    job += b"VCG 1 3 8 110 \r\n\x00\r\nRIGHT 226\nEG 6 27 8 90 " + ink.hex().encode()
    # The MSB is at y=109. The low four bits of CR and LF are
    # 1101 and 1010, reading up from y=105.
    for x, y in [(8, 105), (8, 104), (8, 102), (9, 105), (9, 103)]:
        page.putpixel((x, y), 0)
    stamp(page, tag(), 178, 90)
    save("cpcl_graphic_vertical", job + b"\nPRINT\n", page)

    page = Image.new("L", (240, 128), 255)
    job = header
    for i, x in enumerate((10, 78, 123, 197)):
        cmd = "PCX" if not i else f"PCX{i * 90}"
        job += f"{cmd} {x} 8 ".encode() + pcx() + b"\r\n"
        stamp(page, tag().rotate(i * 90, expand=True), x, 8)
    job += b"PCXMAG 28 64 4 2 " + pcx() + b"\r\nPRINT\r\n"
    stamp(page, tag().resize((180, 54), Image.Resampling.NEAREST), 28, 64)
    save("cpcl_graphic_pcx", job, page)


def dpl():
    # Metric records use 0.1 mm. At 8 dpmm, 5 input units equal 4 dots.
    # Row zero is the last raster row. Each polygon includes its vertices.
    page = Image.new("L", PAPER, 255)
    pen = ImageDraw.Draw(page)
    bottom = PAPER[1] - 1
    job = b"\x02L\rm\rC0010\rR0010\r"
    job += b"1X1100000200020P00100010090009000200160\r"
    pen.polygon([(24, bottom - 24), (80, bottom - 80), (136, bottom - 24)], outline=0)
    job += b"1X1100100200200P00100010020032000500320005002500090025000900200\r"
    pen.rectangle((168, bottom - 80, 208, bottom - 24), fill=0)
    pen.rectangle((208, bottom - 48, 264, bottom - 24), fill=0)
    job += b"1X1100001200020P001000101200320\r"
    pen.line((24, bottom - 104, 264, bottom - 104), fill=0)
    save("dpl_graphic_paths", job + b"E\r", page)

    # Centre (20,60) clips the first circle against the left edge.
    # The border covers the annulus between radii 39.5 and 40.5.
    page = Image.new("L", PAPER, 255)
    job = b"\x02L\rm\r"
    for pattern, col in [(6, 25), (7, 150), (11, 275)]:
        job += f"1X11{pattern:03d}0075{col:04d}C00100010050\r".encode()
        for dy in range(-40, 41):
            for dx in range(-40, 41):
                radius = (dx * dx + dy * dy) ** 0.5
                x, y = col * 4 // 5 + dx, bottom - 60 + dy
                hatch = {6: (dx + dy) % 2 == 0,
                         7: (dx - dy) % 8 == 0 or (dx + dy) % 8 == 7,
                         11: dx % 8 == 0 or dy % 8 == 0}
                if x >= 0 and radius < 40.5 and (radius > 39.5 or hatch[pattern]):
                    page.putpixel((x, y), 0)
    save("dpl_graphic_circles", job + b"E\r", page)

    page = Image.new("L", PAPER, 255)
    job = b"\x02L\rm\r1X1100000200020L280120\rA1\r1X1100000200020B280120010020\r"
    job += b"1X1100000300130L045100\rA2\r1X1100000450130L045015\rE\r"
    page.paste(0, (32, 1520, 224, 1600))
    page.paste(255, (104, 1520, 140, 1600))
    page.paste(0, (104, 1576, 140, 1588))
    save("dpl_graphic_xor", job, page)

    page = Image.new("L", PAPER, 255)
    job = b""
    for kind, blob in [("p", pcx()), ("b", encoded("BMP"))]:
        job += f"\x02ID{kind}TAG{kind}\r".encode() + blob + b"\r"
    job += b"\x02L\rm\r1Y3200000200020TAGp\r1Y2300000200220TAGb\rE\r"
    stamp(page, tag().resize((135, 54), Image.Resampling.NEAREST), 16, 1554)
    stamp(page, tag().resize((90, 81), Image.Resampling.NEAREST), 176, 1527)
    save("dpl_graphic_files", job, page)


if __name__ == "__main__":
    tspl()
    epl()
    cpcl()
    dpl()
