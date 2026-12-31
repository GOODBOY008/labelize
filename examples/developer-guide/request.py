"""Create a template fill request. The language defaults to ZPL."""
from pathlib import Path
import base64
import json
import sys

def request(record, language="zpl"):
    if language not in {"zpl", "epl", "tspl", "cpcl", "dpl"}:
        raise ValueError("Unknown printer language")
    root = Path(".") if language == "zpl" else Path("templates")
    template = (root / f"shipping.tpl.{language}").read_bytes()
    return {
        "language": language,
        "template_base64": base64.b64encode(template).decode("ascii"),
        "values": json.loads(Path(record).read_text(encoding="utf-8")),
    }

if __name__ == "__main__":
    print(json.dumps(request(*sys.argv[1:]), separators=(",", ":")))
