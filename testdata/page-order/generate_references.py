"""Check both Labelary pages against independently specified rectangles."""
from pathlib import Path

from PIL import Image, ImageDraw


def check(name, rectangles):
    image = Image.new("L", (64, 40), 255)
    draw = ImageDraw.Draw(image)
    for bounds in rectangles:
        draw.rectangle(bounds, fill=0)  # Pillow includes both endpoints.
    with Image.open(Path(__file__).with_name(name)) as reference:
        actual = reference.convert("RGBA")
        if actual.size != image.size or actual.tobytes() != image.convert("RGBA").tobytes():
            raise ValueError(f"Unexpected mark positions on {name}")


if __name__ == "__main__":
    check("first.png", [(4, 4, 19, 7), (4, 8, 7, 19), (40, 24, 47, 27)])
    check("second.png", [(48, 20, 51, 31), (40, 28, 51, 31), (20, 8, 23, 11)])
