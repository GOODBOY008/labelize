"""Exercise optional font pack preparation without network access or font files."""

import hashlib
import io
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from tools.fonts import prepare_noto as noto


def download(url, timeout):
    # Tiny, distinct assets make incorrect filenames and license paths visible.
    notices = {
        f"{noto.NOTO}/LICENSE": "Noto-OFL.txt",
        f"{noto.CJK}/LICENSE": "NotoSansCJK-OFL.txt",
    }
    return io.BytesIO(notices.get(url, url.rsplit("/", 1)[1]).encode())


class NotoPackTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.output = Path(tmp.name)
        hashes = {name: hashlib.sha256(name.encode()).hexdigest() for name in noto.SHA256}
        for stub in (patch.dict(noto.SHA256, hashes), patch("sys.stdout", new_callable=io.StringIO)):
            stub.start()
            self.addCleanup(stub.stop)
        fetch = patch.object(noto, "urlopen", side_effect=download)
        self.fetch = fetch.start()
        self.addCleanup(fetch.stop)

    def test_base_pack_and_verified_cache(self):
        manifest = noto.prepare(self.output, [])
        expected = manifest.read_bytes()
        faces = json.loads(expected)["fonts"]
        self.assertEqual([(f["family"], f["path"], f["locales"]) for f in faces], [
            ("sans", "NotoSans-Regular.ttf", []),
            ("arabic", "NotoSansArabic-Regular.ttf", []),
            ("cjk", "NotoSansCJKjp-Regular.otf", []),
        ])
        files = {f["path"] for f in faces} | {"Noto-OFL.txt", "NotoSansCJK-OFL.txt", "fonts.json"}
        self.assertEqual({p.name for p in self.output.iterdir()}, files)
        self.fetch.reset_mock()
        self.assertEqual(noto.prepare(self.output, []).read_bytes(), expected)
        self.fetch.assert_not_called()

    def test_registered_regions_are_explicit_and_ordered(self):
        manifest = noto.prepare(self.output, ["all"])
        self.assertEqual({p.name for p in self.output.iterdir()}, set(noto.SHA256) | {"fonts.json"})
        cjk = [f for f in json.loads(manifest.read_bytes())["fonts"] if f["family"] == "cjk"]
        self.assertEqual([(f["id"], f["locales"]) for f in cjk], [
            ("noto-cjk-jp", []),
            ("noto-cjk-sc", ["zh-CN", "zh-SG", "zh-Hans"]),
            ("noto-cjk-tc", ["zh-TW", "zh-Hant"]),
            ("noto-cjk-hk", ["zh-HK", "zh-MO", "zh-Hant-HK", "zh-Hant-MO"]),
            ("noto-cjk-kr", ["ko"]),
        ])
        # A cached full pack must not leak unrequested variants into the manifest.
        subset = noto.prepare(self.output, ["hk", "sc", "hk"]).read_bytes()
        self.assertEqual(subset, noto.prepare(self.output, ["sc", "hk"]).read_bytes())
        self.assertEqual([f for f in json.loads(subset)["fonts"] if f["family"] == "cjk"],
                         [cjk[0], cjk[1], cjk[3]])

    def test_missing_license_stops_font_installation(self):
        self.fetch.side_effect = lambda *args, **kwargs: io.BytesIO(b"unverified")
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            noto.prepare(self.output, [])
        self.assertEqual(list(self.output.iterdir()), [])

    def test_invalid_download_preserves_previous_pack(self):
        manifest = noto.prepare(self.output, [])
        before = manifest.read_bytes()
        region = self.output / "NotoSansCJKsc-Regular.otf"
        region.write_bytes(b"damaged cache")
        with patch.object(noto, "LIMIT", 64):
            for payload, reason in [(b"incorrect", "SHA-256"), (b"x" * 65, "exceeds")]:
                with self.subTest(reason=reason):
                    self.fetch.side_effect = lambda *args, **kwargs: io.BytesIO(payload)
                    with self.assertRaisesRegex(ValueError, reason):
                        noto.prepare(self.output, ["sc"])
                    self.assertEqual(manifest.read_bytes(), before)
                    self.assertEqual(region.read_bytes(), b"damaged cache")
        self.fetch.side_effect = download
        noto.prepare(self.output, ["sc"])
        self.assertEqual(region.read_bytes(), region.name.encode())
