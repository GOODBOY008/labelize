//! Printable MaxiCode field compaction. Shared characters take their code
//! set from their neighbours, and short runs use shifts. Different legal
//! choices here also change the secondary Reed–Solomon checkwords.
use super::{
    check_message_length, encode_message, latch_sequence, numeric_codewords, symbol_for_set,
    MAXI_CODE_SET, PAD_CODEWORD, SET_A, SET_B, SET_C, SET_COUNT, SET_D, SET_E, SET_FLAGS,
};

const PRIORITY: [usize; 5] = [SET_A, SET_B, SET_C, SET_D, SET_E];
const NUMERIC: usize = SET_COUNT;

fn field_sets(message: &[u8]) -> Vec<usize> {
    let mut sets = Vec::with_capacity(message.len());
    for (i, &byte) in message.iter().enumerate() {
        let flags = MAXI_CODE_SET[byte as usize];
        let next = message.get(i + 1).map(|&b| MAXI_CODE_SET[b as usize]);
        let previous = sets.last().copied();
        let set = PRIORITY
            .into_iter()
            .find(|&s| {
                i > 0
                    && flags & SET_FLAGS[s] != 0
                    && (Some(s) == previous || next == Some(SET_FLAGS[s]))
            })
            .or_else(|| PRIORITY.into_iter().find(|&s| flags & SET_FLAGS[s] != 0))
            .expect("every byte has a MaxiCode alphabet");
        sets.push(set);
    }
    // Mark numeric groups before measuring adjacent alphabet runs.
    let mut i = 0;
    while i + 9 <= message.len() {
        if message[i..i + 9].iter().all(u8::is_ascii_digit) {
            sets[i..i + 9].fill(NUMERIC);
            i += 9;
        } else {
            i += 1;
        }
    }
    sets
}

pub(super) fn encode(message: &[u8], capacity: usize) -> Result<Vec<u8>, String> {
    check_message_length(message.len(), capacity)?;
    let sets = field_sets(message);
    let mut out = Vec::with_capacity(capacity);
    let mut active = SET_A;
    let mut i = 0;
    while i < message.len() {
        let target = sets[i];
        if target == NUMERIC {
            out.extend(numeric_codewords(&message[i..]).expect("marked digit group"));
            i += 9;
            continue;
        }
        let run = sets[i..]
            .iter()
            .take(4)
            .take_while(|&&s| s == target)
            .count();
        // Padding belongs to the final A/B run, making a latch preferable
        // even for one trailing character. Short extended runs still shift.
        let ends_message = i + run == sets.len();
        let mut take = 1;
        if active != target {
            match target {
                SET_A if active == SET_B && run < 4 && !ends_message => {
                    out.push([59, 56, 57][run - 1]);
                    take = run;
                }
                SET_B if active == SET_A && run == 1 && !ends_message => out.push(59),
                SET_C | SET_D | SET_E if run < 4 => {
                    out.push(latch_sequence(active, target)[0]);
                }
                _ => {
                    out.extend_from_slice(latch_sequence(active, target));
                    active = target;
                }
            }
        }
        out.extend(
            message[i..i + take]
                .iter()
                .map(|&byte| symbol_for_set(target, byte)),
        );
        i += take;
    }
    if out.len() > capacity {
        // Packing preferences must never reduce the supported input capacity.
        return encode_message(message, capacity);
    }
    if out.len() < capacity && matches!(active, SET_C | SET_D | SET_E) {
        out.push(63); // latch B for padding
    }
    out.resize(capacity, PAD_CODEWORD);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_bytes_use_context_and_final_letters_share_the_padding_set() {
        assert_eq!(field_sets(b" abc"), [SET_A, SET_B, SET_B, SET_B]);
        assert_eq!(
            field_sets(b"ABC abc"),
            [SET_A, SET_A, SET_A, SET_A, SET_B, SET_B, SET_B]
        );
        assert_eq!(
            field_sets(&[0xbd, 0x1d, 0x1e, 0x04]),
            [SET_C, SET_C, SET_C, SET_E]
        );
        assert_eq!(
            &encode(b"abcdZZ", 93).unwrap()[..9],
            &[63, 1, 2, 3, 4, 63, 26, 26, 33]
        );
        assert_eq!(&encode(b"Xy", 93).unwrap()[..4], &[24, 63, 25, 33]);
    }

    #[test]
    fn extended_runs_distinguish_padding_from_a_visible_latch_to_a() {
        assert_eq!(
            &encode(&[0x80; 4], 93).unwrap()[..8],
            &[60, 60, 48, 48, 48, 48, 63, 33]
        );
        assert_eq!(
            &encode(&[0x80, 0x80, 0x80, 0x80, b'A'], 93).unwrap()[..9],
            &[60, 60, 48, 48, 48, 48, 58, 1, 33]
        );
    }

    #[test]
    fn contextual_choices_preserve_full_capacity() {
        let mixed = [b'A', 0xbd, 0x1d, 0x1e, 0x04].repeat(12);
        assert_eq!(
            encode(&mixed, 93).unwrap(),
            encode_message(&mixed, 93).unwrap()
        );
        assert_eq!(encode(&[b'9'; 138], 93).unwrap().len(), 93);
        assert!(encode(&[b'9'; 139], 93).is_err());
    }
}
