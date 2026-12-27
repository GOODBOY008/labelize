"""Offline checks for the notes shared by the release skill and tag workflow."""

import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

from release_notes import render


TAG = "v1.2.3"
REPO = "example/labelize"
HEAD = "## [1.2.3] - 2026-12-27"
SCRIPT = Path(__file__).with_name("release_notes.py").resolve()


class ReleaseNotesTests(unittest.TestCase):
    def test_only_the_requested_entry_with_literal_examples(self):
        entry = """Keep using `POST /convert`.

### Scan results

| Before | After |
| --- | --- |
| 000123 | 000124 |

```md
## [1.2.3] - 2026-12-27
[Example](docs/example.md)
```

~~~text
## [1.2.2] - 2026-12-20
~~~

Keep `[literal](docs/inline.md)` unchanged."""
        source = f"""## [Unreleased]
Future
## [1.2.30] - 2026-12-28
Another version
{HEAD}

{entry}

## [1.2.2] - 2026-12-20
Older"""
        self.assertEqual(render(source, TAG, REPO), entry)

    def test_release_navigation_and_document_anchors(self):
        root = f"https://github.com/{REPO}"
        links = (f"[Guide](docs/USAGE.md#cli) · [GitHub release]({root}/releases/tag/{TAG})"
                 " · [Other](https://example.org/docs/a) · [Here](#here)")
        self.assertEqual(
            render(f"{HEAD}\n{links}", TAG, REPO),
            f"[Guide]({root}/blob/{TAG}/docs/USAGE.md#cli) · "
            f"[Full changelog]({root}/blob/{TAG}/CHANGELOG.md#123---2026-12-27)"
            " · [Other](https://example.org/docs/a) · [Here](#here)",
        )

    def test_invalid_entries_fail_before_publication(self):
        for source in (
            "## [Unreleased]\nOnly a draft",
            f"{HEAD}\n\n## [1.2.2] - 2026-01-01\nOld",
            f"{HEAD}\nOne\n{HEAD}\nTwo",
            "## [1.2.3] - 2026-02-30\nBad date",
            f"{HEAD}\n```\n## Unexpected",
            f"{HEAD}\n" + "x" * 125_001,
        ):
            with self.subTest(source=source[:60]), self.assertRaises(ValueError):
                render(source, TAG, REPO)

    def test_preview_and_readback(self):
        with tempfile.TemporaryDirectory() as tmp:
            def run(*args, body=""):
                return subprocess.run(
                    [sys.executable, SCRIPT, *args], cwd=tmp, text=True, input=body,
                    capture_output=True, env=dict(os.environ, GITHUB_REPOSITORY=REPO),
                )

            Path(tmp, "Cargo.toml").write_text('[package]\nversion = "1.2.3"\n')
            Path(tmp, "CHANGELOG.md").write_text(f"{HEAD}\nFirst\nSecond\n")
            preview = run(TAG)
            self.assertEqual(preview.returncode, 0, preview.stderr)
            self.assertEqual(preview.stdout, "First\nSecond\n")
            self.assertNotEqual(run("v1.2.4").returncode, 0)
            self.assertEqual(run(TAG, "--check", body="First\r\nSecond\r\n").returncode, 0)
            self.assertNotEqual(run(TAG, "--check", body="First\nChanged").returncode, 0)

            # The version entry exists, but the manifest still names the previous release.
            Path(tmp, "Cargo.toml").write_text('[package]\nversion = "1.2.2"\n')
            self.assertNotEqual(run(TAG).returncode, 0)
            self.assertEqual(run(TAG, "--draft").stdout, preview.stdout)
            self.assertEqual(run(TAG, "--draft", "--check", body=preview.stdout).returncode, 0)
            self.assertNotEqual(run(TAG, "--draft", "--check", body="Old").returncode, 0)

    def test_correction_uses_the_reviewed_revision(self):
        with tempfile.TemporaryDirectory() as tmp:
            def git(*args):
                return subprocess.check_output(["git", *args], cwd=tmp, text=True).strip()

            git("init", "-q")
            path = Path(tmp, "CHANGELOG.md")
            path.write_text(f"{HEAD}\n[Guide](docs/USAGE.md)\n")
            git("add", "CHANGELOG.md")
            git("-c", "user.name=Test", "-c", "user.email=test@example.org",
                "-c", "commit.gpgsign=false", "commit", "-qm", "Reviewed correction")
            sha = git("rev-parse", "HEAD")
            path.write_text(f"{HEAD}\nUncommitted text\n")
            notes = subprocess.check_output(
                [sys.executable, SCRIPT, TAG, "--revision", sha],
                cwd=tmp, text=True, env=dict(os.environ, GITHUB_REPOSITORY=REPO),
            )
            self.assertEqual(notes, f"[Guide](https://github.com/{REPO}/blob/{sha}/docs/USAGE.md)\n")


if __name__ == "__main__":
    unittest.main()
