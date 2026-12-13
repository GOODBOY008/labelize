"""Prepare a local Noto font pack for Labelize's --font-config option."""

import argparse
import hashlib
import json
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPException
from pathlib import Path
from tempfile import TemporaryDirectory
from urllib.request import urlopen


RAW = "https://raw.githubusercontent.com/notofonts"
NOTO = f"{RAW}/noto-fonts/ffebf8c1ee449e544955a7e813c54f9b73848eac"
CJK = f"{RAW}/noto-cjk/f8d157532fbfaeda587e826d4cd5b21a49186f7c/Sans"
LIMIT = 16 * 1024 * 1024
SHA256 = {
    "Noto-OFL.txt": "0dab92d0544f7b233403f14b84a663bdbfa746982eda629e7f4f9ffe1b036feb",
    "NotoSansCJK-OFL.txt": "6a73f9541c2de74158c0e7cf6b0a58ef774f5a780bf191f2d7ec9cc53efe2bf2",
    "NotoSans-Regular.ttf": "b85c38ecea8a7cfb39c24e395a4007474fa5a4fc864f6ee33309eb4948d232d5",
    "NotoSansArabic-Regular.ttf": "ceea25b464a656dc3b26849bab9356740401af62aedf1bfa8b7f0d9b75925b1b",
    "NotoSansCJKjp-Regular.otf": "68a3fc98800b2a27b371f2fb79991daf3633bd89309d4ffaa6946fd587f375b5",
    "NotoSansCJKsc-Regular.otf": "2c76254f6fc379fddfce0a7e84fb5385bb135d3e399294f6eeb6680d0365b74b",
    "NotoSansCJKtc-Regular.otf": "dce08bd4fd91aa8aa76ed8fea4b694c2dfb8550f67871e326843212ddbeb88b4",
    "NotoSansCJKhk-Regular.otf": "97c937514d645eae90415d30ba025e08a94d5bdffdc627404864f90aa0c7d83b",
    "NotoSansCJKkr-Regular.otf": "6bcb2a0703aa137e874fc2dffa85f6c21ba9a67fa329e81b8c801663af7e992a",
}
REGIONS = {
    "sc": ("SimplifiedChinese", ["zh-CN", "zh-SG", "zh-Hans"]),
    "tc": ("TraditionalChinese", ["zh-TW", "zh-Hant"]),
    "hk": ("TraditionalChineseHK", ["zh-HK", "zh-MO", "zh-Hant-HK", "zh-Hant-MO"]),
    "kr": ("Korean", ["ko"]),
}


def ensure_asset(path, url):
    """Reuse verified files offline. Never install a partial or modified download."""
    expected = SHA256[path.name]
    if path.is_file() and path.stat().st_size <= LIMIT:
        if hashlib.sha256(path.read_bytes()).hexdigest() == expected:
            return
    print(f"Downloading {path.name}", flush=True)
    with urlopen(url, timeout=90) as response:
        data = response.read(LIMIT + 1)
    if len(data) > LIMIT:
        raise ValueError(f"{path.name} exceeds 16 MiB")
    if hashlib.sha256(data).hexdigest() != expected:
        raise ValueError(f"Unexpected SHA-256 for {path.name}")
    with TemporaryDirectory(dir=path.parent) as staging:
        temp = Path(staging) / path.name
        temp.write_bytes(data)
        temp.replace(path)


def prepare(output, regions):
    output.mkdir(parents=True, exist_ok=True)
    # Verify both license notices before any fonts are installed, even if a
    # later download fails and the user keeps the partially populated cache.
    ensure_asset(output / "Noto-OFL.txt", f"{NOTO}/LICENSE")
    ensure_asset(output / "NotoSansCJK-OFL.txt", f"{CJK}/LICENSE")

    assets = {}
    fonts = []
    for family, name in [("sans", "NotoSans"), ("arabic", "NotoSansArabic")]:
        filename = f"{name}-Regular.ttf"
        assets[filename] = f"{NOTO}/hinted/ttf/{name}/{filename}"
        fonts.append(dict(id=f"noto-{family}", family=family, path=filename, locales=[]))

    # JP is the untagged default and first choice in automatic mode.
    for region, (subdir, tags) in {"jp": ("Japanese", []), **REGIONS}.items():
        if region != "jp" and "all" not in regions and region not in regions:
            continue
        filename = f"NotoSansCJK{region}-Regular.otf"
        assets[filename] = f"{CJK}/OTF/{subdir}/{filename}"
        fonts.append(dict(id=f"noto-cjk-{region}", family="cjk", path=filename, locales=tags))

    with ThreadPoolExecutor(max_workers=3) as pool:
        jobs = [pool.submit(ensure_asset, output / name, url) for name, url in assets.items()]
        for job in jobs:
            job.result()

    # Only publish the manifest once every selected font and license is available.
    manifest = output / "fonts.json"
    with TemporaryDirectory(dir=output) as staging:
        temp = Path(staging) / manifest.name
        temp.write_bytes((json.dumps({"fonts": fonts}, indent=2) + "\n").encode("utf-8"))
        temp.replace(manifest)
    return manifest


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, default=Path("output/noto"),
                        help="Generated font directory (default: output/noto)")
    parser.add_argument("--regions", nargs="+", choices=["all", *REGIONS], default=[],
                        help="Include regional CJK fonts in addition to the JP default")
    args = parser.parse_args()
    try:
        print(f"Ready: --font-config {prepare(args.output, args.regions)}")
    except (OSError, HTTPException, ValueError) as error:
        parser.exit(1, f"Cannot prepare Noto fonts: {error}\n")
