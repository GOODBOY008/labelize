"""Check browser preview packaging without a Rust or WASM build."""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import build


class PreviewAssetsTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.dist = self.root / "workers/dist"
        self.preview = self.dist / "assets/preview"
        self.enterContext(patch.multiple(build, ROOT=self.root, DIST=self.dist))
        for name in ("logo-icon.svg", "social-preview.png"):
            self.write("docs/" + name, b"image")

    def write(self, path, data):
        dest = self.root / path
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(data)

    def test_docs_build_needs_no_wasm(self):
        build.build()
        self.assertTrue((self.dist / "index.html").is_file())
        self.assertFalse(self.preview.exists())

    def test_hosted_build_copies_only_worker_and_imports(self):
        self.write("workers/preview-worker.js", b"worker")
        self.write("wasm/npm/labelize_wasm_bg.js", b"bindings")
        self.write("wasm/npm/labelize_wasm_bg.wasm", b"\0asm\xff")
        self.write("wasm/npm/init.mjs", b"node")
        build.build(with_preview=True)
        self.assertEqual({p.name: p.read_bytes() for p in self.preview.iterdir()}, {
            "worker.js": b"worker",
            "labelize_wasm_bg.js": b"bindings",
            "labelize_wasm_bg.wasm": b"\0asm\xff",
        })

    def test_hosted_build_rejects_incomplete_engine(self):
        self.write("workers/preview-worker.js", b"worker")
        self.write("wasm/npm/labelize_wasm_bg.js", b"bindings")
        with self.assertRaisesRegex(FileNotFoundError, "labelize_wasm_bg.wasm"):
            build.build(with_preview=True)


if __name__ == "__main__":
    unittest.main()
