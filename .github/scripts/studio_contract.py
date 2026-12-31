#!/usr/bin/env python3
"""Build the Studio adapter with this checkout and test the real host.

Usage: python3 .github/scripts/studio_contract.py ../labelize-studio
The second repository's dependency pin and lockfile remain untouched.
"""
import argparse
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

ROOT = Path(__file__).resolve().parents[2]
ENGINE = "labelize-studio-engine"
DAEMON = "labelize-printer-daemon"
EXE = ".exe" if os.name == "nt" else ""


def adapter_copy(studio, dest, version):
    # Include current sources for local runs, but never copy an existing
    # build, Git metadata, cargo overrides or a user profile into the test.
    dest.mkdir()
    for name in ("Cargo.toml", "Cargo.lock"):
        shutil.copyfile(studio / name, dest / name)
    for name in ("crates", "vendor", "examples", "scripts"):
        # Give the disposable sources fresh mtimes even for archived adapters.
        shutil.copytree(studio / name, dest / name, copy_function=shutil.copy,
                        ignore=shutil.ignore_patterns(".git", "target", "__pycache__", ".codegraph"))
    path = dest / "crates/engine/Cargo.toml"
    manifest = path.read_text(encoding="utf8")
    pin = tomllib.loads(manifest)["dependencies"]["labelize"]["version"]
    if not re.fullmatch(r"=\d+\.\d+\.\d+", pin):
        raise ValueError(f"Expected an exact Studio SDK pin, found {pin!r}")
    manifest, count = re.subn(
        r'(?m)^(labelize = \{ version = ")' + re.escape(pin) + '"',
        lambda match: match[1] + "=" + version + '"', manifest)
    if count != 1:
        raise ValueError("Unexpected Studio engine manifest layout")
    path.write_text(manifest, encoding="utf8")
    print(f"Isolated Studio adapter: {pin} -> local {version}", flush=True)


def engine_test(binary_dir, executable, *args):
    # Studio discovers the bundled engine beside its caller. Cargo can put
    # each test executable in a different build directory. Exercise the same
    # sibling lookup as a release without modifying Cargo's artifacts.
    with tempfile.TemporaryDirectory(prefix="studio-test-", dir=binary_dir) as work:
        shutil.copy2(Path(binary_dir) / (ENGINE + EXE), work)
        harness = shutil.copy2(executable, work)
        return subprocess.call([harness, *args])


def host_contract(cargo):
    for consumer in (DAEMON, "labelize-printer", "labelize-printer-core", "labelize-printer-updater"):
        host = cargo("tree", "--locked", "-p", consumer, "--target", "all",
                     "--edges", "normal", "--prefix", "none", capture=True)
        if any(line.startswith("labelize v") for line in host.splitlines()):
            raise RuntimeError(f"{consumer} must use the isolated engine")


def run(studio):
    version = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf8"))["package"]["version"]
    target = Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target/studio-contract")).resolve()
    # Cargo can reuse a newer same-version workspace binary from another
    # checkout. Keep the warm in-tree CI target and isolate shared targets.
    if not target.is_relative_to(ROOT):
        key = hashlib.sha256(os.fsencode(ROOT) + b"\0" + os.fsencode(studio)).hexdigest()[:16]
        target /= f"studio-contract-{key}"
    env = dict(os.environ, CARGO_TARGET_DIR=str(target))
    env.pop("LABELIZE_ENGINE_REVISION", None)
    subprocess.run(["cargo", "build", "--locked", "--features", "serve,vector", "--bin", "labelize"],
                   cwd=ROOT, env=env, check=True)
    binary = target / "debug"
    cli = binary / ("labelize" + EXE)
    env["LABELIZE_CLI"] = str(cli)
    with tempfile.TemporaryDirectory(prefix="studio-contract-") as tmp:
        project = Path(tmp) / "studio"
        adapter_copy(studio, project, version)
        patch = "patch.crates-io.labelize.path=" + json.dumps(str(ROOT), ensure_ascii=False)

        def cargo(*args, capture=False):
            return subprocess.run(["cargo", "--config", patch, *args], cwd=project, env=env,
                                  check=True, text=True, stdout=subprocess.PIPE if capture else None).stdout

        # Let Cargo replace the registry package in the temporary lockfile.
        # Check the actual edge before locking the remainder of the build.
        tree = cargo("tree", "-p", ENGINE, "--depth", "1", "--prefix", "none",
                     "--edges", "normal", capture=True)
        if f"labelize v{version} ({ROOT})" not in tree.splitlines():
            raise RuntimeError(f"Studio did not select the candidate SDK:\n{tree}")
        lock = tomllib.loads((project / "Cargo.lock").read_text(encoding="utf8"))
        sdk = [pkg for pkg in lock["package"] if pkg["name"] == "labelize"]
        if len(sdk) != 1 or "source" in sdk[0] or sdk[0]["version"] != version:
            raise RuntimeError("Unexpected registry or duplicate SDK in the test graph")
        host_contract(cargo)
        cargo("build", "--locked", "-p", ENGINE, "-p", DAEMON)
        from studio_device import check_engine, verify
        check_engine(project, binary, version, env)
        runner = [sys.executable, str(Path(__file__).resolve()), "--engine-test", str(binary)]
        cargo("--config", 'target."cfg(all())".runner=' + json.dumps(runner, ensure_ascii=False),
              "test", "--locked", "-p", ENGINE, "--lib", "--tests")
        subprocess.run([sys.executable, "scripts/test/native-contract.py", "--decode",
                        "--bin-dir", binary, "--labelize", cli], cwd=project, env=env, check=True)
        # Run the frozen templates from Labelize, independent of the pinned
        # adapter's example exporter and test harness.
        history = Path(__file__).with_name("studio_history.py")
        subprocess.run([sys.executable, history, project, binary], cwd=project, env=env, check=True)
        # Keep design intent across the process and storage boundaries.
        # These fixtures are part of the reviewed adapter checkout, not the
        # caller's desktop profile or another checkout of Studio main.
        for suite in ("known-symbols.py", "check-design-outputs.py"):
            subprocess.run([sys.executable, "scripts/test/" + suite, "--bin-dir", binary],
                           cwd=project, env=env, check=True)
        verify(ROOT, project, binary, env)
        print(f"Studio verified against {ROOT} ({version})", flush=True)


if __name__ == "__main__":
    if sys.argv[1:2] == ["--engine-test"]:
        sys.exit(engine_test(*sys.argv[2:]))
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("studio", type=Path)
    run(parser.parse_args().studio.resolve())
