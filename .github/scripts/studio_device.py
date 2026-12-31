"""Prove that an SDK-only change reaches a fixed Studio adapter, then roll it back."""
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib


def source_contract(project):
    """Catch regressions to the previous independent sizing and fallback paths."""
    design = project / "crates/engine/src/design"
    require = {
        "symbols.rs": (".measure_symbol(", ".plan_native_field("),
        "print_template/dpl.rs": ("DeviceIssue::permits_fixed_artwork",),
        "print_template/native.rs": (".plan_line(",),
    }
    for name, calls in require.items():
        text = (design / name).read_text(encoding="utf8")
        for call in calls:
            if call not in text:
                raise RuntimeError(f"Missing SDK operation {name}: {call}")

    # The mutation checks runtime behavior. Also reject the old copy of
    # the device rules, even when a fixture doesn't select that code path.
    forbidden = re.compile(
        r"\bfn\s+(?:layout_encoded|(?:min(?:imum)?|symmetric|default)_quiet(?:_modules)?|"
        r"max_module|pitch_allowed|dpl_pitch)\b|"
        r"\.(?:resolve_quiet(?:_checked)?|module_checked)\s*\(|"
        r"\b(?:Barcode|ObjectKind)::Code128\s*=>\s*(?:Some\(\s*)?\d|"
        r"\b(?:const|static)\s+[A-Z0-9_]*(?:QUIET|PITCH)(?:_MODULES)?\s*:[^=;]+=\s*\d|"
        r"\bquiet_modules\s*(?:<|>=|==|!=)\s*(?:9|10|11)\b"
    )
    for path in project.glob("crates/*/src/**/*.rs"):
        text = path.read_text(encoding="utf8")
        text = re.sub(r"(?ms)^#\[cfg\(test\)\]\s*mod\s+\w+\s*\{.*?^\}", "", text)
        match = forbidden.search(re.sub(r"(?m)//.*", "", text))
        if match:
            raise RuntimeError(f"Duplicate printer constraint in {path.relative_to(project)}: {match[0]}")


def digest(project):
    files = [project / name for name in ("Cargo.toml", "Cargo.lock")]
    files.extend(p for p in (project / "crates").rglob("*") if p.is_file())
    files.append(project / "scripts/test/device-feedback.py")
    result = hashlib.sha256()
    for file in sorted(files):
        result.update(file.relative_to(project).as_posix().encode() + b"\0")
        result.update(hashlib.sha256(file.read_bytes()).digest())
    return result.hexdigest()


def check_engine(project, binary, version, env):
    """Reject a stale build even when a prior adapter can render the fixture."""
    revisions = json.loads((project / "crates/engine/adapter-revisions.json").read_bytes())
    program = "labelize-studio-engine" + (".exe" if os.name == "nt" else "")
    with tempfile.TemporaryDirectory(prefix="studio-info-") as tmp:
        info = Path(tmp) / "identity.json"
        subprocess.run([binary / program, "info", "--output", info], check=True, env=env, timeout=30)
        identity = json.loads(info.read_bytes())
    if (identity["labelize_version"] != version or identity["revision"] != revisions.get(version, 1)
            or "device_feedback_v1" not in identity["capabilities"]):
        raise RuntimeError(f"Unexpected Studio engine for Labelize {version}: {identity}")
    return identity


def exercise(project, binary, minimum, env):
    subprocess.run([sys.executable, "scripts/test/device-feedback.py", "--decode",
                    "--bin-dir", binary, "--minimum", str(minimum)],
                   cwd=project, env=env, check=True, timeout=180)


def verify(root, project, binary, env):
    """Use fresh profiles. Never install the synthetic engine or edit either checkout."""
    engine = "labelize-studio-engine"
    suffix = ".exe" if os.name == "nt" else ""
    daemon = "labelize-printer-daemon" + suffix
    source_contract(project)
    before = digest(project)

    def digest_file(path):
        with path.open("rb") as source:
            return hashlib.file_digest(source, "sha256").digest()

    original = digest_file(binary / (engine + suffix))
    host = digest_file(binary / daemon)
    with tempfile.TemporaryDirectory(prefix="studio-device-") as folder:
        sdk = Path(folder).resolve() / "sdk"
        sdk.mkdir()
        for item in ("Cargo.toml", "Cargo.lock", "README.crate.md", "build.rs"):
            if (root / item).is_file():
                shutil.copyfile(root / item, sdk / item)
        for item in ("src", "licenses"):
            shutil.copytree(root / item, sdk / item)
        policy = sdk / "src/margins.rs"
        raw = policy.read_text(encoding="utf8")
        match, = re.finditer(r"(?m)^pub\(crate\) const CODE128_QUIET: u16 = (\d+);$", raw)
        minimum = int(match[1])
        policy.write_text(raw[:match.start(1)] + str(minimum + 1) + raw[match.end(1):], encoding="utf8")
        exercise(project, binary, minimum, env)
        # Isolate even Cargo's binary path. The real candidate is still
        # needed by the released-host compatibility test after this run.
        trial = Path(folder).resolve() / "build"
        config = "patch.crates-io.labelize.path=" + json.dumps(str(sdk), ensure_ascii=False)
        args = ["cargo", "--config", config]
        test_env = dict(env, CARGO_TARGET_DIR=str(trial))
        tree = subprocess.check_output([*args, "tree", "--locked", "-p", engine, "--edges",
                                        "normal", "--depth", "1", "--prefix", "none"],
                                       cwd=project, env=test_env, text=True)
        version = tomllib.loads((sdk / "Cargo.toml").read_text(encoding="utf8"))["package"]["version"]
        if f"labelize v{version} ({sdk})" not in tree.splitlines():
            raise RuntimeError("Studio did not link the SDK with the altered device constraint")
        subprocess.run([*args, "build", "--locked", "-p", engine], cwd=project, env=test_env, check=True)
        changed = trial / "debug"
        if check_engine(project, changed, version, env) != check_engine(project, binary, version, env):
            raise RuntimeError("The SDK-only change altered the Studio protocol identity")
        shutil.copy2(binary / daemon, changed / daemon)
        if digest_file(changed / daemon) != host:
            raise RuntimeError("Device test did not reuse the same host")
        exercise(project, changed, minimum + 1, env)
        if (before != digest(project) or original != digest_file(binary / (engine + suffix))
                or host != digest_file(binary / daemon)):
            raise RuntimeError("Device test changed Studio or the original engine")
        exercise(project, binary, minimum, env)
    print(f"PASS SDK-only margin {minimum} -> {minimum + 1} -> {minimum}, unchanged Studio {before}",
          flush=True)
