#!/bin/sh
set -eu
language=$1
case "$language" in
  zpl|epl|tspl|cpcl|dpl) ;;
  *) echo "Expected zpl, epl, tspl, cpcl or dpl" >&2; exit 2 ;;
esac
base=http://127.0.0.1:8080
dir=out/http/$language
mkdir -p "$dir"
for name in order next; do
  python3 request.py "$name.json" "$language" > "$dir/$name.json"
  curl -fsS "$base/template/fill" -H 'Content-Type: application/json' \
      --data-binary "@$dir/$name.json" -o "$dir/$name.$language"
  curl -fsS "$base/validate?language=$language" \
      --data-binary "@$dir/$name.$language" -o "$dir/$name.check.json"
  python3 -c 'import json,sys
report = json.load(open(sys.argv[1]))
if report.get("ok") is not True or report.get("labels") != 1:
    raise SystemExit("Expected one parsed label. Check the input.")
print(report)' "$dir/$name.check.json"
  curl -fsS "$base/convert?output=png&width=100&height=50&dpmm=8" \
      -H "Content-Type: application/$language" \
      --data-binary "@$dir/$name.$language" -o "$dir/$name.png"
done
