//! Resolve equal-length ECC 200 encodings for printable mixed-case fields.
use datamatrix::EncodationType::{self, Ascii, Text, C40};
use datamatrix::{data::encode_data, DataMatrix, Segment};

#[derive(Clone, Copy)]
struct Step {
    words: usize,
    runs: usize,
    mode: EncodationType,
    end: usize,
}

/// Number of base-40 values, including a shift for punctuation or the other case.
fn values(byte: u8, mode: EncodationType) -> usize {
    match (byte, mode) {
        (b' ' | b'0'..=b'9', _) | (b'A'..=b'Z', C40) | (b'a'..=b'z', Text) => 1,
        _ => 2,
    }
}

/// Plan backwards so that equal costs keep the earliest possible end of a run.
/// Each suffix starts in ASCII. Compact runs include both latch and unlatch.
fn plan(bytes: &[u8]) -> Vec<Step> {
    let n = bytes.len();
    let mut steps = vec![
        Step {
            words: 0,
            runs: 0,
            mode: Ascii,
            end: n
        };
        n + 1
    ];
    // For each alphabet, keep the best (words, runs, end) for each possible
    // number of leftover values. Extending a run depends only on this remainder,
    // so we can consider every complete triplet boundary in linear time.
    let mut tails = [[None::<(usize, usize, usize)>; 3]; 2];
    for i in (0..n).rev() {
        let pair = bytes[i].is_ascii_digit() && bytes.get(i + 1).is_some_and(u8::is_ascii_digit);
        let end = i + if pair { 2 } else { 1 };
        let mut best = Step {
            words: steps[end].words + 1,
            runs: steps[end].runs,
            mode: Ascii,
            end,
        };
        for (tail, mode) in tails.iter_mut().zip([Text, C40]) {
            let next = steps[i + 1];
            let stop = (next.words + 2, next.runs + 1, i + 1);
            tail[0] = Some(tail[0].map_or(stop, |old| old.min(stop)));

            // Prepend this character. Each triplet crossing costs two words.
            let count = values(bytes[i], mode);
            tail.rotate_right(count);
            for (words, _, _) in tail[..count].iter_mut().flatten() {
                *words += 2;
            }
            let Some((words, runs, end)) = tail[0] else {
                continue;
            };
            // Prefer fewer mode changes. For a tie, latch early if the
            // first two characters fit in one triplet. Two shifted characters
            // are cheaper to start in ASCII. This matches the Labelary capture.
            let early = bytes
                .get(i + 1)
                .is_some_and(|&b| count + values(b, mode) <= 3);
            let cost = (words, runs);
            let current = (best.words, best.runs);
            if cost < current || (cost == current && early) {
                best = Step {
                    words,
                    runs,
                    mode,
                    end,
                };
            }
        }
        steps[i] = best;
    }
    steps
}

pub(super) fn mixed_words(bytes: &[u8], auto: &DataMatrix) -> Option<Vec<u8>> {
    if !bytes.iter().all(|b| (b' '..=b'~').contains(b))
        || !bytes.iter().any(u8::is_ascii_lowercase)
        || !bytes.iter().any(u8::is_ascii_uppercase)
    {
        return None;
    }
    let steps = plan(bytes);
    let data = auto.data_codewords();
    let used = steps[0].words;
    // Only resolve ties with room for an explicit unlatch and padding.
    // Keep the automatic encoder's size and its end-of-symbol optimizations.
    if steps[0].runs == 0 || data.get(used) != Some(&129) {
        return None;
    }
    let symbols = auto.size.into();
    let mut words = Vec::with_capacity(data.len());
    let mut i = 0;
    while i < bytes.len() {
        let Step { mode, mut end, .. } = steps[i];
        while end < bytes.len() && steps[end].mode == mode {
            end = steps[end].end;
        }
        let len = steps[i].words - steps[end].words;
        let (part, _) =
            encode_data(&[Segment::Data(&bytes[i..end])], &symbols, mode, false).ok()?;
        if part.get(len) != Some(&129) {
            return None;
        }
        words.extend_from_slice(&part[..len]);
        i = end;
    }
    // A packed triplet may itself contain 129. Confirm the entire padding
    // sequence before accepting this as an equal-length alternative.
    super::pad_words(&mut words, data.len(), false);
    (words[used..] == data[used..] && words != data).then_some(words)
}
