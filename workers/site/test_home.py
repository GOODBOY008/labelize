"""Check the bilingual homepage as served before any JavaScript runs."""
import json
import unittest
from html import escape

from demo import load_demos
from home import render_home
from shell import PUBLIC_ORIGIN, REPOSITORY


class HomepageTest(unittest.TestCase):
    def test_localized_search_and_share_metadata(self):
        for locale, language, path, title in [
            ("en", "en", "/", "Labelize — Zebra ZPL Viewer & Thermal Label Converter"),
            ("zh", "zh-CN", "/zh/", "Labelize — 斑马打印机 ZPL 在线预览与标签转换工具"),
        ]:
            with self.subTest(locale=locale):
                page = render_home(locale, load_demos())
                data = json.loads(page.split('<script type="application/ld+json">', 1)[1]
                                  .split("</script>", 1)[0])
                self.assertEqual(data["@type"], "WebPage")
                self.assertEqual(data["about"]["codeRepository"], REPOSITORY)
                self.assertEqual(data["name"], title)
                self.assertEqual(data["inLanguage"], language)
                self.assertEqual(data["url"], PUBLIC_ORIGIN + path)
                self.assertIn(f'<link rel="canonical" href="{PUBLIC_ORIGIN}{path}">', page)
                for lang, route in [("en", "/"), ("zh-CN", "/zh/"), ("x-default", "/")]:
                    self.assertIn(f'hreflang="{lang}" href="{PUBLIC_ORIGIN}{route}"', page)

                description = data["description"]
                for term in ["斑马打印机" if locale == "zh" else "Zebra printer", "PNG", "PDF"]:
                    self.assertIn(term, description)
                self.assertIn(f'<title>{escape(title)}</title>', page)
                self.assertIn(f'<meta name="description" content="{escape(description)}">', page)
                for attr, prefix in [("property", "og"), ("name", "twitter")]:
                    self.assertIn(f'{attr}="{prefix}:title" content="{escape(title)}"', page)
                    self.assertIn(f'{attr}="{prefix}:description" content="{escape(description)}"', page)

    def test_brand_examples_are_visible_without_switching_tabs(self):
        for locale, terms in [
            ("en", ["Zebra ZPL", "Eltron EPL", "TSC TSPL", "Zebra mobile CPCL", "Datamax-O’Neil DPL"]),
            ("zh", ["斑马打印机（ZPL）", "Eltron（EPL）", "TSC 台半（TSPL）",
                    "斑马移动打印机（CPCL）", "Datamax-O’Neil（DPL）"]),
        ]:
            with self.subTest(locale=locale):
                demos = load_demos()
                page = render_home(locale, demos)
                intro = page.split("</h1><p>", 1)[1].split("</p>", 1)[0]
                self.assertIn("斑马打印机" if locale == "zh" else "Zebra", intro)
                self.assertIn("TSC", intro)
                caption = page.split("<figcaption>", 1)[1].split("</figcaption>", 1)[0]
                for term in terms:
                    self.assertIn(term, caption)
                for language in demos:
                    self.assertIn(f'data-language="{language}"', page)
                self.assertIn(f'href="{escape(demos["zpl"]["url"])}"', page)
                self.assertIn('href="/playground/"', page)
