"""Rebuild masks with Pillow, Segno 1.6.6 and pdf417gen 0.8.1.

Coordinates below are dots on the finished sheet. No renderer output is
read. The ZPL captures have their own zpl-layout-provenance.json manifest.
"""
from pathlib import Path

from PIL import Image, ImageDraw
import pdf417gen
import segno

ROOT = Path(__file__).resolve().parent
PAPER = 812, 1624
CW = (None, Image.Transpose.ROTATE_270, Image.Transpose.ROTATE_180, Image.Transpose.ROTATE_90)


def paper(size=PAPER):
    return Image.new("L", size, 255)


def bar(page, x, y, w, h, ink=0):
    page.paste(ink, (x, y, x + w, y + h))


def frame(page, x, y, w, h, pen):
    ImageDraw.Draw(page).rectangle((x, y, x + w - 1, y + h - 1), outline=0, width=pen)


def save(name, job, page):
    language = name.split("_")[0]
    source = job if isinstance(job, bytes) else job.encode()
    if language == "dpl":
        source = source.replace(b"\n", b"\r")
    (ROOT / f"{name}.{language}").write_bytes(source)
    page.save(ROOT / f"{name}.png")


def epl():
    # ZB changes the feed edge for the entire buffer, including the margins.
    job = """ZB
R38,54
N
LO12,20,342,53
LO12,73,65,151
LO113,106,171,44
LO113,180,275,44
LW26,38,139,18
P1
"""
    page = paper()
    for rect in [(50, 74, 342, 53), (50, 127, 65, 151), (151, 160, 171, 44),
                 (151, 234, 275, 44), (64, 92, 139, 18, 255)]:
        bar(page, *rect)
    save("epl_layout_bottom", job, page.transpose(CW[2]))

    # q re-centres the image buffer, preserves the top margin and clips at
    # both edges. 812 - 503 leaves one more dot on the far side.
    job = """N
R78,27
q503
ZT
LO-42,16,197,43
LO203,16,41,197
LO312,16,271,43
LO26,160,432,26
P1
"""
    page = paper()
    for rect in [(154, 43, 155, 43), (357, 43, 41, 197),
                 (466, 43, 191, 43), (180, 187, 432, 26)]:
        bar(page, *rect)
    save("epl_layout_width", job, page)

    # R after q restores the full head. The last Z wins, even after drawing.
    job = """ZB
q264
R88,64
N
LO0,0,587,39
LO545,39,42,170
LO0,131,435,78
ZT
P1
"""
    page = paper()
    bar(page, 88, 64, 587, 39)
    bar(page, 633, 103, 42, 170)
    bar(page, 88, 195, 435, 78)
    save("epl_layout_reference", job, page)


def tspl():
    # Both origins are relative to the final SHIFT. Its single-argument
    # form replaces only Y. The inverted region moves with the bars.
    job = """SIZE 360 dot,240 dot
DIRECTION 1
REFERENCE 12,18
CLS
BAR 10,8,139,54
REFERENCE 32,28
SHIFT 29,30
BAR 108,80,138,86
REVERSE 125,94,80,34
SHIFT 11
PRINT 1
"""
    page = paper((360, 240))
    bar(page, 51, 37, 139, 54)
    bar(page, 169, 119, 138, 86)
    bar(page, 186, 133, 80, 34, 255)
    save("tspl_layout_shift", job, page)

    # DIRECTION 0,1 reverses the vertical axis only. An earlier reference
    # is retained on the first record even when the shift is set later.
    job = """SIZE 361 dot,239 dot
DIRECTION 0,1
CLS
REFERENCE 19,23
BAR 5,0,154,35
BAR 5,35,42,147
REFERENCE 0,0
BAR 147,121,145,32
BAR 278,48,112,43
SHIFT -34,7
PRINT 1
"""
    page = paper((361, 239))
    for rect in [(0, 174, 144, 35), (0, 27, 32, 147),
                 (113, 79, 145, 32), (244, 141, 112, 43)]:
        bar(page, *rect)
    save("tspl_layout_mirror", job, page)

    # All nine anchors on the same printed grid. A known mask makes each
    # quarter turn observable. A 63-dot symbol has a half-dot midpoint.
    def qr(module, turn):
        code = segno.make_qr("A12", error="M", mode="alphanumeric", version=1,
                             mask=3, boost_error=False)
        tile = paper((21, 21))
        tile.putdata([0 if bit else 255 for row in code.matrix for bit in row])
        tile = tile.resize((21 * module, 21 * module), Image.Resampling.NEAREST)
        return tile.transpose(CW[turn]) if turn else tile

    job = "SIZE 480 dot,480 dot\nDIRECTION 1\nCLS\n"
    page = paper((480, 480))
    for i in range(9):
        row, col = divmod(i, 3)
        x, y = 47 + col * 160, 47 + row * 160
        u, v = x + (0, 31, 63)[col], y + (0, 31, 63)[row]
        job += f'QRCODE {u},{v},M,3,A,{i%4*90},J{i+1},M2,S3,"A12"\n'
        page.paste(qr(3, i % 4), (x, y))
    save("tspl_layout_qr_grid", job + "PRINT 1\n", page)

    job = """SIZE 416 dot,234 dot
DIRECTION 1
REFERENCE 4,7
CLS
QRCODE 54,86,M,8,A,90,J5,M2,S3,X99,"A12"
QRCODE 229,150,M,8,A,180,J9,M2,S3,X106,"A12"
QRCODE 254,50,M,4,A,270,J1,M2,S3,X125,"A12"
PRINT 1
"""
    page = paper((416, 234))
    for x, y, module, turn in [(16, 51, 4, 1), (128, 52, 5, 2), (258, 57, 4, 3)]:
        page.paste(qr(module, turn), (x, y))
    save("tspl_layout_qr_area", job, page)

    # PDF417 uses counterclockwise angles. Use a separate encoder for the
    # four-row, two-column symbol and leave clear space around every copy.
    rows = pdf417gen.encode("LAYOUT", columns=2, security_level=1)
    tile = pdf417gen.render_image(rows, scale=2, ratio=4, padding=0).convert("L")
    assert tile.size == (206, 32)
    page = paper((560, 560))
    job = "SIZE 560 dot,560 dot\nDIRECTION 1\nREFERENCE 10,10\nCLS\n"
    for i in range(4):
        y, x = (v * 280 for v in divmod(i, 2))
        job += f'PDF417 {x},{y},260,260,{90*i},E1M1W2H8C2,"LAYOUT"\n'
        symbol = tile.transpose(CW[-i]) if i else tile
        page.paste(symbol, (x + 140 - symbol.width // 2, y + 140 - symbol.height // 2))
    save("tspl_layout_pdf_area", job + "PRINT 1\n", page)


def cpcl():
    header = "! 8 203 203 240 1\nPAGE-WIDTH 360\n"
    job = header + """XY 24 18
BOX 303 218 3
X 52
Y -1
LINE 45 196 45 26
LINE 94 238 94 26
X -1
Y 144
L 52 278 144 26
XY -1 -1
L 255 188 275 188 10
PRINT
"""
    page = paper((360, 240))
    frame(page, 32, 18, 280, 200, 4)
    for y, w in [(45, 145), (94, 187), (144, 227)]:
        bar(page, 60, y, w, 27)
    bar(page, 263, 188, 21, 11)
    save("cpcl_layout_axes", job, page)

    # 21 right becomes 24. TEMP-MOVE subtracts 8. Positive Y moves up.
    job = "! U1 MOVE 21 30\n" + header + """LINE 4 6 168 6 39
L 4 6 4 218 24
BOX 58 84 224 201 5
L 269 84 343 84 116
TEMP-MOVE -8 -12
PRINT
"""
    page = paper((360, 240))
    bar(page, 28, 0, 165, 28)
    bar(page, 28, 0, 25, 201)
    frame(page, 82, 66, 167, 117, 6)
    bar(page, 293, 66, 67, 117)
    save("cpcl_layout_move", job, page)

    # Utility width and an aborted drawing survive into the printed label.
    # The final alignment moves both old and new marks exactly once.
    job = """! U1 PERSIST ON
! 0 200 200 240 1
PW 360
L 17 20 272 20 33
L 17 20 17 200 19
ABORT
! 0 200 200 240 1
PW 0
L 73 80 191 80 27
L 73 138 246 138 27
TEMP-MOVE 32 8
PRINT
"""
    page = paper((360, 240))
    bar(page, 49, 12, 256, 34)
    bar(page, 49, 12, 20, 181)
    bar(page, 105, 72, 119, 28)
    bar(page, 105, 130, 174, 28)
    save("cpcl_layout_persist", job, page)

    # The packed bytes include a space, CR LF, NUL and "X". None of
    # those bytes belongs to the omitted coordinate list.
    job = b"! 0 203 203 112 1\nPW 208\nXY 28 28\n"
    bits = bytes.fromhex("FF20FFFF800D0A0180580001FFFFFFFF") * 8
    job += b"CG 4 32 " + bits + b"\nX 120\nEG 4 32 " + bits.hex().upper().encode()
    job += b"\nXY -1 -1\nBOX 12 12 167 76 2\nPRINT\n"
    page = paper((208, 112))
    frame(page, 12, 12, 156, 64, 3)
    tile = Image.frombytes("1", (32, 32), bits).convert("L").point(lambda v: 255 - v)
    for x in (28, 120):
        page.paste(tile, (x, 28))
    save("cpcl_layout_bytes", job, page)


def dpl():
    # Imperial offsets of 50 and 25 units remain 12.7 and 6.35 mm.
    # Coordinates are converted after the physical lengths are added.
    job = """\x02L
C0050
R0025
m
1X1100001000050L375060
C0260
1X1100002250050L140060
n
1X1100001400010L093020
E
"""
    page = paper()
    bar(page, 142, 1445, 300, 48)
    bar(page, 248, 1345, 112, 48)
    bar(page, 228, 1248, 189, 41)
    save("dpl_layout_units", job, page)

    # Fixed-width system commands run together. Kc offsets use 1/100 inch.
    job = """\x02KcLRY;CO50;RO25
\x02m\x02M1300\x02L
1X1100000600050L265070
1X1100001850050L050165
1X1100001850165L293070
E
"""
    page = paper()
    bar(page, 142, 1469, 212, 56)
    bar(page, 142, 1293, 40, 132)
    bar(page, 234, 1369, 234, 56)
    save("dpl_layout_page", job, page.transpose(CW[2]))

    # Literal narrow/wide modules for Code 39 *A1* at ratio 2:1, checked
    # with ZXing-C++. Each narrow module is two dots, HRI is off.
    bits = "100101101101011010100101101101001010110100101101101"
    bars = paper((102, 48))
    for n, bit in enumerate(bits):
        if bit == "1":
            bar(bars, 2 * n, 0, 2, 48)

    # The four symbols radiate from their unrotated bottom-left corners.
    page = paper()
    job = "\x02L\nm\n"
    for turn, (col, row, x, y) in enumerate([
            (120, 500, 96, 1176), (460, 500, 368, 1224),
            (460, 160, 266, 1496), (120, 160, 48, 1394)]):
        job += f"{turn+1}a42060{row:04}{col:04}A1\n"
        page.paste(bars.transpose(CW[turn]) if turn else bars, (x, y))
    save("dpl_layout_turns", job + "E\n", page)

    # M toggles at record boundaries. The wide top edge and narrow sides
    # must reflect as a unit. Two asymmetric symbols test the module order.
    job = """\x02L
m
1a4206003200080A1
M
1a4206003200530A1
1X1100001000530B178130016010
1X1100001400470L062050
M
1X1100001000080B178130016010
1X1100001400140L062050
E
"""
    page = paper()
    page.paste(bars, (64, 1320))
    page.paste(bars.transpose(Image.Transpose.FLIP_LEFT_RIGHT), (322, 1320))
    for x in (64, 282):
        bar(page, x, 1440, 142, 104)
        bar(page, x + 8, 1453, 126, 78, 255)
    bar(page, 112, 1472, 50, 40)
    bar(page, 326, 1472, 50, 40)
    save("dpl_layout_mirror", job, page)


if __name__ == "__main__":
    epl()
    tspl()
    cpcl()
    dpl()
