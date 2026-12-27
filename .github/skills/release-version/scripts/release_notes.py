#!/usr/bin/env python3
"""Render a Labelize changelog entry for GitHub, or check a published body on stdin."""

import argparse
from datetime import date
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib


def render(changelog, tag, repository, revision=None):
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+(?:[-+][0-9A-Za-z.+-]+)?", tag):
        raise ValueError("expected a version tag such as v1.16.1")

    root = f"https://github.com/{repository}"
    blob = f"{root}/blob/{revision or tag}"
    release_link = f"[GitHub release]({root}/releases/tag/{tag})"
    # Keep examples literal. Only adapt the two link forms used by the changelog.
    inline = re.compile(
        r"(?P<ticks>`+).*?(?P=ticks)|\]\((?:\./)?(?P<doc>docs/[^)\s]+)\)|"
        + re.escape(release_link)
    )

    def link(match):
        if match["ticks"]:
            return match[0]
        if match["doc"]:
            return f"]({blob}/{match['doc']})"
        return f"[Full changelog]({blob}/CHANGELOG.md#{anchor})"

    header = f"## [{tag[1:]}]"
    lines = []
    fence = None
    anchor = None
    active = False
    for line in changelog.splitlines():
        if fence:
            if fence.fullmatch(line):
                fence = None
        elif opening := re.match(r" {0,3}(`{3,}|~{3,})", line):
            marker = opening[1]
            fence = re.compile(r" {0,3}%s{%d,}\s*" % (marker[0], len(marker)))
        elif re.match(r"^##(?:\s|$)", line):
            active = line.startswith(header)
            if active:
                if anchor:
                    raise ValueError(f"duplicate {header}")
                if not re.fullmatch(re.escape(header) + r" - \d{4}-\d{2}-\d{2}", line):
                    raise ValueError(f"expected {header} - YYYY-MM-DD")
                date.fromisoformat(line[-10:])
                anchor = re.sub(r"[^a-z0-9 -]", "", line[3:].lower()).replace(" ", "-")
            continue
        elif active:
            line = inline.sub(link, line)
        if active:
            lines.append(line)

    if active and fence:
        raise ValueError(f"unclosed code fence in {header}")
    body = "\n".join(lines).strip("\n")
    if not body.strip():
        raise ValueError(f"missing or empty {header} entry")
    if len(body) > 125_000:
        raise ValueError("release notes would be truncated by action-gh-release")
    return body


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("tag")
    parser.add_argument("--check", action="store_true", help="compare with the release body on stdin")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--draft", action="store_true", help="preview before bumping Cargo.toml")
    mode.add_argument("--revision", help="full commit SHA of an approved documentation correction")
    args = parser.parse_args()

    if args.revision:
        if not re.fullmatch("[0-9a-f]{40}", args.revision):
            parser.error("--revision requires a full commit SHA")
        source = subprocess.check_output(
            ["git", "show", f"{args.revision}:CHANGELOG.md"], encoding="utf-8"
        )
    else:
        if not args.draft:
            with open("Cargo.toml", "rb") as manifest:
                version = tomllib.load(manifest)["package"]["version"]
            if args.tag != f"v{version}":
                parser.error(f"{args.tag} does not match Cargo.toml version {version}")
        source = Path("CHANGELOG.md").read_text(encoding="utf-8")

    repo = os.environ.get("GITHUB_REPOSITORY", "GOODBOY008/labelize")
    try:
        body = render(source, args.tag, repo, args.revision)
    except ValueError as error:
        parser.error(str(error))
    if args.check:
        if sys.stdin.read().replace("\r\n", "\n").strip("\n") != body:
            parser.error(f"published notes differ from the {args.tag} changelog entry")
    else:
        print(body)


if __name__ == "__main__":
    main()
