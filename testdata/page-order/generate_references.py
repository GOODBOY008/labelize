"""Draw the two expected pages directly in printer dots. Requires Pillow."""
from pathlib import Path

from PIL import Image, ImageDraw


def save(name, rectangles):
    image = Image.new("L", (64, 40), 255)
    draw = ImageDraw.Draw(image)
    for bounds in rectangles:
        draw.rectangle(bounds, fill=0)  # Pillow includes both endpoints.
    image.save(Path(__file__).with_name(name))


if __name__ == "__main__":
    save("first.png", [(4, 4, 19, 7), (4, 8, 7, 19), (40, 24, 47, 27)])
    save("second.png", [(48, 20, 51, 31), (40, 28, 51, 31), (20, 8, 23, 11)])
