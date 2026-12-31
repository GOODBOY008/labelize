#!/bin/sh
# Run from examples/developer-guide. Preserve any local template edits.
set -eu
src=../../testdata/templates
stage() {
  if [ ! -e "$2" ]; then
    cp "$src/$1" "$2"
  fi
}
stage first.json order.json
stage printers/first.zpl input.zpl
stage printers/shipping.tpl.zpl shipping.tpl.zpl
mkdir -p templates
for lang in epl tspl cpcl dpl; do
  stage "printers/shipping.tpl.$lang" "templates/shipping.tpl.$lang"
done
