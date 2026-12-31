#!/bin/sh
set -eu
language=$1
case "$language" in
  zpl)   template=shipping.tpl.zpl ;;
  tspl|epl|cpcl|dpl) template="templates/shipping.tpl.$language" ;;
  *) echo "Expected zpl, epl, tspl, cpcl or dpl" >&2; exit 2 ;;
esac
dir=out/cli/$language
mkdir -p "$dir"
for name in order next; do
  labelize template fill "$template" --data "$name.json" -o "$dir/$name.$language"
  labelize template render "$template" --data "$name.json" \
      --width 100 --height 50 --dpmm 8 -o "$dir/$name.png"
done
if [ "$language" = zpl ]; then
  cat "$dir/order.zpl" "$dir/next.zpl" > "$dir/batch.zpl"
  labelize convert "$dir/batch.zpl" --width 100 --height 50 --dpmm 8 \
      --mode vector --all-pages -t pdf -o "$dir/batch.pdf"
fi
