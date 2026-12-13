# Offline test fonts

These modified fonts cover the seven `^CFN`, `^CFJ` and `^CFL` samples and the
Hebrew `^CF0` example in the [parent directory](../). They are test fixtures
only. The Hebrew face is a general Unicode fallback for that single sample.
The production renderer uses fonts registered by the caller.

| File | Renamed family | Upstream source and copyright | License |
| --- | --- | --- | --- |
| `sans.ttf` | Labelize Test Sans | [Noto Sans Regular 2.008](https://github.com/notofonts/noto-fonts/blob/ffebf8c1ee449e544955a7e813c54f9b73848eac/hinted/ttf/NotoSans/NotoSans-Regular.ttf), © 2015–2021 Google LLC | [SIL OFL 1.1](Noto-OFL.txt) |
| `cjk.otf` | Labelize Test CJK | [Noto Sans CJK JP Regular 2.004](https://github.com/notofonts/noto-cjk/blob/f8d157532fbfaeda587e826d4cd5b21a49186f7c/Sans/OTF/Japanese/NotoSansCJKjp-Regular.otf), © 2014–2021 Adobe | [SIL OFL 1.1](NotoSansCJK-OFL.txt) |
| `arabic.ttf` | Labelize Test Arabic | [Noto Sans Arabic Regular 2.009](https://github.com/notofonts/noto-fonts/blob/ffebf8c1ee449e544955a7e813c54f9b73848eac/hinted/ttf/NotoSansArabic/NotoSansArabic-Regular.ttf), © 2015–2021 Google LLC | [SIL OFL 1.1](Noto-OFL.txt) |
| `hebrew.ttf` | Labelize Test Hebrew ExtraCondensed | [Noto Sans Hebrew ExtraCondensed Bold 3.000](https://github.com/notofonts/noto-fonts/blob/ffebf8c1ee449e544955a7e813c54f9b73848eac/hinted/ttf/NotoSansHebrew/NotoSansHebrew-ExtraCondensedBold.ttf), © 2019 Google Inc. | [SIL OFL 1.1](Noto-OFL.txt) |

The [subset script](../../../tools/fonts/subset_labelary_i18n.py) reads literal
UTF-8 `^FD` fields, preserves their code points and dependent layout glyphs,
removes hinting and changes the family and PostScript names. It keeps the
original metrics, copyright and licensing records.

## Regeneration

Only regenerate after an intentional fixture or font change. From the
repository root, use a Python environment with fontTools 4.60.2.

```sh
python3 -m pip install fonttools==4.60.2
python3 tools/fonts/prepare_noto.py
base=https://raw.githubusercontent.com/notofonts/noto-fonts/ffebf8c1ee449e544955a7e813c54f9b73848eac
file=NotoSansHebrew-ExtraCondensedBold.ttf
curl -fL "$base/hinted/ttf/NotoSansHebrew/$file" -o "output/noto/$file"
python3 tools/fonts/subset_labelary_i18n.py
git diff --stat -- testdata/labelary_i18n/fonts/
```

The [preparation script](../../../tools/fonts/prepare_noto.py) downloads missing
pack files. The extra download supplies the Hebrew source. The subset script
checks every SHA-256 hash before processing the corresponding source.
Subsetting and ordinary tests run offline.

For intentional updates, render the seven family samples in Printer mode
using the full pack and a manifest pointing the same families at the subsets.
For Hebrew, compare the full face and subset as general fallbacks (omit
`family`) with `--text-mode unicode --strict-glyphs`. Require identical PNG
pixels for each pair.
