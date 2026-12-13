"""Build the Cloudflare project's static pages and assets into workers/dist."""
import argparse
from pathlib import Path
import shutil
import xml.etree.ElementTree as ET

from demo import load_demos
from docsite import write_docs
from home import render_home
from shell import PUBLIC_ORIGIN

SITE = Path(__file__).resolve().parent
ROOT = SITE.parents[1]
DIST = SITE.parent / "dist"


def copy_preview(assets):
    # Only the worker and its two relative imports belong in the browser.
    preview = assets / "preview"
    preview.mkdir()
    shutil.copyfile(ROOT / "workers" / "preview-worker.js", preview / "worker.js")
    for name in ("labelize_wasm_bg.js", "labelize_wasm_bg.wasm"):
        shutil.copyfile(ROOT / "wasm" / "npm" / name, preview / name)


def build(*, with_preview=False):
    if DIST.exists():
        shutil.rmtree(DIST)
    assets = DIST / "assets"
    shutil.copytree(SITE / "assets", assets)
    for name in ("logo-icon.svg", "social-preview.png"):
        shutil.copyfile(ROOT / "docs" / name, assets / name)
    if with_preview:
        copy_preview(assets)

    demos = load_demos()
    (assets / "demo" / "order.zpl").write_text(demos["zpl"]["source"], encoding="ascii")
    for locale in ("en", "zh"):
        directory = DIST if locale == "en" else DIST / locale
        directory.mkdir(exist_ok=True)
        (directory / "index.html").write_text(render_home(locale, demos), encoding="utf-8")
    write_docs(DIST)

    pages = ["/" + file.relative_to(DIST).as_posix().removesuffix("index.html")
             for file in DIST.rglob("index.html")]
    sitemap = ET.Element("urlset", xmlns="http://www.sitemaps.org/schemas/sitemap/0.9")
    for path in sorted([*pages, "/playground/"]):
        ET.SubElement(ET.SubElement(sitemap, "url"), "loc").text = PUBLIC_ORIGIN + path
    ET.ElementTree(sitemap).write(DIST / "sitemap.xml", encoding="utf-8", xml_declaration=True)
    print(f"Built {len(pages)} pages in {DIST}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--with-preview", action="store_true",
                        help="Package the browser preview engine built by ./wasm/build.sh")
    build(with_preview=parser.parse_args().with_preview)
