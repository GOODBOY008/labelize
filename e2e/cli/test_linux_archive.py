"""Start the packaged Linux CLI in clean Debian runtimes and verify both outputs."""

import subprocess
import sys
import tempfile
from pathlib import Path

from PIL import Image
from pypdf import PdfReader


def verify_archive(archive: Path, suite: str) -> None:
    fixture = Path(__file__).resolve().parents[1] / "testdata" / "sample.zpl"
    print(f"Testing {archive.name} on Debian {suite}", flush=True)
    with tempfile.TemporaryDirectory() as tmp:
        output = Path(tmp)
        subprocess.run(
            [
                "docker", "run", "--rm", "--platform", "linux/amd64",
                "-v", f"{archive}:/release.tar.gz:ro",
                "-v", f"{fixture}:/sample.zpl:ro",
                "-v", f"{output}:/out",
                "-w", "/tmp", f"debian:{suite}-slim",
                "sh", "-ec", """
                    getconf GNU_LIBC_VERSION
                    tar -xzf /release.tar.gz
                    ./labelize --version
                    ./labelize convert /sample.zpl -o /out/sample.png
                    ./labelize convert /sample.zpl --type pdf --mode vector -o /out/sample.pdf
                    test -s Unifont-OFL.txt
                    test -s Roboto-Condensed-Apache2.txt
                    test -s Roboto-Flex-OFL.txt
                """,
            ],
            check=True,
        )
        with Image.open(output / "sample.png") as png:
            assert png.format == "PNG", f"Unexpected image format on {suite}"
            assert png.convert("L").getextrema() == (0, 255), f"Expected a label with ink on {suite}"
        pages = PdfReader(output / "sample.pdf").pages
        assert len(pages) == 1, f"Expected a single PDF page on {suite}"
        assert "Hello Labelize E2E" in (pages[0].extract_text() or ""), f"Missing vector text on {suite}"


if __name__ == "__main__":
    archive_path = Path(sys.argv[1]).resolve(strict=True)
    for debian_suite in ("bookworm", "trixie"):
        verify_archive(archive_path, debian_suite)
