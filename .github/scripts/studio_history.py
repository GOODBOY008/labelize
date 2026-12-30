#!/usr/bin/env python3
"""Exercise the candidate SDK through the actual Studio process boundary."""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import runpy
import subprocess
import tempfile

from PIL import Image
import zxingcpp

DATA = Path(__file__).resolve().parents[2] / "testdata"
HISTORY = DATA / "templates" / "history"
LANGUAGES = {"zpl", "tspl", "epl", "cpcl", "dpl"}
# Expected objects come from the archived byte directories. The equivalent
# ZPL files have no object IDs, even when the field numbers happen to match.
SHIPPING_FIELDS = [(1, "text", "text"), (2, "text", "text"),
                   (3, "code128", "barcode"), (4, "qr", "barcode")]
COLLISION_FIELDS = [(1, "code128", "barcode")]


def sha(data):
    return hashlib.sha256(data).hexdigest()


def check(condition, *context):
    if not condition:
        raise AssertionError(context)


class Adapter:
    def __init__(self, host, engine):
        self.host = host
        self.binary = engine
        caps = set(host.identity["capabilities"])
        check({"bind_template_v3", "bind_template_v4", "job_diagnostics_v4",
               "device_capabilities_v1", "job_reasons_v1", "design_output_v1",
               "bound_output_v1", "template_export_v1"} <= caps, caps)

    def invoke(self, folder, operation, **fields):
        envelope = dict(protocol=1, operation=dict(operation=operation, **fields))
        request = folder / "operation.json"
        response = folder / "response.json"
        response.unlink(missing_ok=True)
        request.write_text(json.dumps(envelope, default=str), encoding="utf8")
        subprocess.run([self.binary, "run", "--request", request, "--response", response],
                       cwd=folder, env=self.host.env, check=True, timeout=90)
        message = json.loads(response.read_bytes())
        check(message["engine"] == self.host.identity and not message["error"],
              operation, message.get("error"))
        return message["result"]

    def bind(self, folder, language, template, values, height, expected):
        source = folder / "source"
        source.write_bytes(template)
        settings = dict(self.host.config, width_mm=100., height_mm=height,
                        job_policy=dict(paper="fixed", clock_unix_ms=0))
        request = folder / "bind.json"
        request.write_text(json.dumps(dict(input=str(source), kind=language, settings=settings,
                                            template=dict(language=language, values=values))), encoding="utf8")
        old, new = folder / "old", folder / "new"
        for version, target in [(3, old), (4, new)]:
            success = self.invoke(folder, f"bind_template_v{version}", request=request, directory=target)
            check(success, language, version, json.loads((target / "template.json").read_bytes()))
        check({f.name for f in old.iterdir()} == {"filled.job", "template.json"}, "v3 schema")
        job = (new / "filled.job").read_bytes()
        check(job == (old / "filled.job").read_bytes(), language, "changed job")
        check(source.read_bytes() == template, language, "rewritten template")
        metadata = (new / "template-map.json").read_bytes()
        mapping = json.loads(metadata)
        check(mapping["template_sha256"] == mapping["source_sha256"] == sha(template)
              and mapping["input_sha256"] == sha(job) and mapping["dpmm"] == 8
              and mapping["kind"] == language and not mapping["design"], "wrong source", language)
        check(len(mapping["fields"]) == len(expected), folder.name, "missing or extra fields")
        for number, (field, (obj, kind, role)) in enumerate(zip(mapping["fields"], expected), start=1):
            source = field["source"]
            check(source["field"] == number and source["object"] == (None if language == "zpl" else obj),
                  folder.name, "field ordinal cannot substitute for an object", source)
            check((source["kind"], source["role"]) == (kind, role), folder.name, "wrong field role", source)
        return job, sha(metadata), settings

    def analyze(self, folder, language, settings, digest, output="preview"):
        dest = folder / "validation"
        job = dict(input=folder / "new" / "filled.job", directory=dest, kind=language,
                   output=output, settings=settings, expected_report_id=None)
        reply = self.invoke(folder, "render_explained_job_v4", request=job, map_sha256=digest)
        report = reply["report"]
        check(report["complete"] and len(report["pages"]) == 1, language, "incomplete")
        page, = report["pages"]
        check(page["template"]["map_sha256"] == digest, language, "missing map")
        facts, = report["quality"]["pages"]
        if output == "preview":
            check(reply["status"] == "ready" and reply["artifacts"] == ["page-1.png"], reply["status"])
            pixels = (dest / "page-1.png").read_bytes()
        else:
            check(reply["status"] == "analyzed" and not dest.exists(), language, "unapproved output")
            pixels = None
        return report, page, facts, pixels


def shipping(adapter, out):
    manifest = json.loads((HISTORY / "manifest.json").read_bytes())
    check(len(manifest["exports"]) == 2 and len(manifest["orders"]) == 2, "shipping fixtures")
    cases = []
    for version, group in manifest["exports"].items():
        check(set(group["templates"]) == LANGUAGES, version, "incomplete languages")
        for language, fixture in group["templates"].items():
            template = (HISTORY / fixture["file"]).read_bytes()
            check(sha(template) == fixture["sha256"], version, language, "stale template")
            for name, values in manifest["orders"].items():
                folder = out / f"{version}-{language}-{name}"
                folder.mkdir()
                job, digest, settings = adapter.bind(
                    folder, language, template, values, 50., SHIPPING_FIELDS)
                check(sha(job) == fixture["jobs"][name], folder.name, "historical job changed")
                for mode in ("raster", "vector"):
                    settings["render_mode"] = mode
                    target = folder / "validation"
                    _, page, facts, png = adapter.analyze(folder, language, settings, digest)
                    target.rename(folder / mode)
                    warnings = [f for f in page["findings"] if f["severity"] == "warning"]
                    expected = []
                    if language == "epl":
                        if version == "v0.6.1":
                            expected.append("media.reference")
                        expected.append("media.approximate")
                        check(warnings[-1]["reason"]["code"] == "media.continuous", folder.name)
                    check([w["code"] for w in warnings] == expected, folder.name, warnings)
                    check(facts["checked_barcodes"] == 2 and not facts["damaged_barcodes"]
                          and not facts["uncertain_barcodes"], folder.name, facts)
                    risks = facts["findings"]
                    if language == "cpcl" and name == "second":
                        risk, = risks
                        check(risk["code"] == "barcode.quiet_zone_intrusion"
                              and risk["affected_dots"] == [568, 126, 570, 129]
                              and risk["changed_dots"] == 6, folder.name, risk)
                    else:
                        check(not risks, folder.name, risks)
                    with Image.open(io.BytesIO(png)) as image:
                        codes = zxingcpp.read_barcodes(image.convert("L"))
                        check(image.size == (800, 400), folder.name, image.size)
                    check({c.format for c in codes} == {zxingcpp.BarcodeFormat.Code128,
                                                        zxingcpp.BarcodeFormat.QRCode}
                          and [c.text for c in codes] == [values["order_no"]] * 2,
                          folder.name, [c.text for c in codes])
                    cases.append(dict(case=folder.name, mode=mode, input_sha256=sha(job),
                                      symbols=[c.text for c in codes], warnings=expected,
                                      risks=[f["code"] for f in risks]))
    check(len(cases) == 40 and sum(bool(c["risks"]) for c in cases) == 4, "shipping coverage")
    print("PASS 40 archived shipping outputs, 80 symbols and four expected CPCL margin findings", flush=True)
    return cases


def check_delivery(host, helpers, scan, name, language, job, value, damaged, quality):
    """Submit the exact filled bytes, independently of the preview's source map."""
    delivery = Path(host.config["output_dir"])
    before = set(delivery.iterdir())
    task = host.deliver(name, job, "held" if damaged else "saved", "fixed", language)
    key = task["id"]
    report = host.read("job", key, "--report")
    check(report["input_sha256"] == sha(job) and report["quality"] == quality, name, "preview drift")
    check(task["engine"] == host.identity and task["settings"]["render_mode"] == host.config["render_mode"],
          name, "wrong engine or render mode")
    if damaged:
        check(task["lifecycle"]["hold"] == "approval" and set(delivery.iterdir()) == before,
              name, "publication without consent")
        decision = ["approve", key, "--revision", str(task["lifecycle"]["revision"])]
        check(host.run(*decision).returncode and host.read("job", key) == task
              and set(delivery.iterdir()) == before, name, "generic approval")
        host.read(*decision, "--accept-damaged-barcodes")
        check(host.run(*decision, "--accept-damaged-barcodes").returncode, name, "replayed decision")

        def saved():
            current = host.read("job", key)
            check(current["state"] not in ("failed", "cancelled"), name, current["state"])
            return current if current["state"] == "saved" else None

        task = helpers["eventually"](saved)
        consent = task["lifecycle"]["confirmation"]
        check(consent["consent"] == "damaged_barcodes" and consent["report_id"] == report["report_id"],
              name, "confirmation not tied to the inspected job")
    check(len(task["lifecycle"]["decisions"]) == int(damaged), name, "unexpected decision")
    files = task["output_files"]
    after = set(delivery.iterdir())
    check(len(files) == task["page_count"] == 1 and before < after and len(after - before) == 1
          and Path(files[0]).suffix == "." + host.config["format"], name, "expected one delivery")
    pages = list(scan(files))
    # A confirmed damaged label can be unreadable. Damage is established by
    # measured ink changes, never by the success or failure of a decoder.
    check(len(pages) == 1 and (damaged or pages == [[value]]), name, pages)
    return dict(pages=len(pages), decisions=len(task["lifecycle"]["decisions"]),
                output_sha256=sha(Path(files[0]).read_bytes()))


def collisions(adapter, out, native):
    """Use archived short-value layouts. Never re-export them with the long record."""
    hashes = json.loads((DATA / "quality" / "filled.json").read_bytes())
    inputs = []
    for language in sorted(LANGUAGES):
        for art, value in [("mark", "ABC123"), ("mark", "ABCDEFGHIJKL"), ("blank", "ABCDEFGHIJKL")]:
            stem = f"{language}-{art}"
            template = (DATA / "quality" / "bytes" / f"{stem}.tpl").read_bytes()
            folder = out / f"{stem}-{value}"
            folder.mkdir()
            job, digest, settings = adapter.bind(
                folder, language, template, {"code": value}, 40., COLLISION_FIELDS)
            check(sha(job) == hashes[stem][value], folder.name, "record bytes changed")
            damaged = art == "mark" and value == "ABCDEFGHIJKL"
            inputs.append((folder, language, job, digest, settings, value, damaged))

    host = adapter.host
    delivery = Path(host.config["output_dir"])
    check(not any(delivery.iterdir()), "preview or binding published output")
    cases = []
    for mode in ("raster", "vector"):
        for fmt in ("png", "pdf"):
            host.config.update(width_mm=100., height_mm=40., render_mode=mode, format=fmt)
            config = out / "settings.json"
            config.write_text(json.dumps(host.config), encoding="utf8")
            host.read("settings", "--file", config)
            for folder, language, job, digest, settings, value, damaged in inputs:
                name = f"{folder.name}-{mode}-{fmt}"
                settings.update(render_mode=mode, format=fmt)
                render = "vector_pdf" if mode == "vector" and fmt == "pdf" else "render"
                report, _, facts, _ = adapter.analyze(folder, language, settings, digest,
                                                      render if damaged else "inspect")
                check(facts["damaged_barcodes"] == int(damaged) and not facts["uncertain_barcodes"],
                      name, facts)
                if damaged:
                    check(any(f["code"] == "barcode.occluded" and f["changed_dots"] > 0
                              for f in facts["findings"]), name)
                else:
                    check(not facts["findings"], name, facts)
                result = check_delivery(host, native["helpers"], native["scan"], name, language,
                                        job, value, damaged, report["quality"])
                cases.append(dict(case=folder.name, mode=mode, format=fmt, delivery=result,
                                  report_id=report["report_id"], damage=facts["damaged_barcodes"]))
    check(len(cases) == len(list(delivery.iterdir())) == 60 and sum(c["damage"] for c in cases) == 20,
          "risk coverage")
    print("PASS 20 unapproved damaging outputs withheld and 40 clear controls", flush=True)
    print("PASS 60 single deliveries, 20 explicit approvals and 40 readable controls", flush=True)
    return cases


def run(studio, binary, out):
    native = runpy.run_path(str(studio / "scripts/test/native-contract.py"))
    tools = native["helpers"]
    host = tools["Host"](out, binary)
    try:
        adapter = Adapter(host, binary / tools["ENGINE"])
        results = dict(engine=host.identity, shipping=shipping(adapter, out), risk=collisions(adapter, out, native))
        (out / "history.json").write_text(json.dumps(results, indent=2) + "\n", encoding="utf8")
    finally:
        host.idle()


if __name__ == "__main__":
    if not __debug__ or os.environ.get("PYTHONOPTIMIZE"):
        raise RuntimeError("Use Python with assertions enabled for the Studio contract")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("studio", type=Path)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--keep", type=Path, help="new directory for inspecting local results")
    args = parser.parse_args()
    if args.keep:
        args.keep.mkdir(parents=True)
        run(args.studio.resolve(), args.binary.resolve(), args.keep.resolve())
    else:
        with tempfile.TemporaryDirectory(prefix="studio-history-") as tmp:
            run(args.studio.resolve(), args.binary.resolve(), Path(tmp).resolve())
