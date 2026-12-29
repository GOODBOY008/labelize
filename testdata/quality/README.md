# Printer output regression inputs

These are synthetic labels. Keep the template, actual record and native job
separate. Updating the template with a new exporter can conceal a reader
regression. To replay them run `cargo test --test e2e_quality --features vector`.
`SHA256SUMS` identifies the original files and `filled.json` identifies the
native jobs for both records. All coordinates are half-open printer dots.

The independent Studio 1.16.3 r1 and 1.16.4 r1 engines exported a variable
Code 128 at (5,10) mm, 35 × 10 mm on 100 × 40 mm stock at 8 dots/mm. The
sample was ABC123, centered, with automatic pitch and no caption. The mark is
a filled black rectangle at (42,8) mm, 10 × 14 mm. Blank controls omit only
that rectangle. The files marked legacy are the 1.16.3 CPCL export and the
exact ABC123 jobs. The other templates come from 1.16.4. EPL uses a 24-dot
gap. Fill each template using the language in the filename and field `code`.

| Case | Prior observation | Required behavior |
| --- | --- | --- |
| CPCL width 2, ABC123 | 202 dots on 1.16.3 and 303 on 1.16.4 | Preserve 303 dots and report symbol damage inside the mark at x=336…381. Width 1 from the newer template fits. |
| ABCDEFGHIJKL in the short-value template | The symbol reaches x=413 (exclusive) in all five languages | Check actual ink in the 77-dot intersection. The short and unmarked controls must not gain a conflict. |
| EPL Aztec | The reverse request matched normal output on both releases | Check white bars on a black background against normal and larger positive controls. See [EPL guide p. 65](https://cpws.zebra.com/cpws/docs/eltron/epl2/EPL2_Prog.pdf#page=65). |
| Ordinary EPL conversions | The marker moved from x=10 to 226 or 58 in 16 of 24 calls on 1.16.4 | Check positions, not just canvas size. Record intentional centering separately. |

`conversions.json` contains three inputs and eight options per input.
The expected hashes are row-major 8-bit grayscale pixels from 1.16.3,
independently matched by both the native and local Worker conversions.
The two input variants with width declarations expose the origin change.

The initial input test locks the source bytes and geometry. Position,
reverse printing and damage detection are separate assertions for their
respective fixes. A successful file write alone does not prove a scan.
