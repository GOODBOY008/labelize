use super::bit_matrix::BitMatrix;
use image::RgbaImage;

// Interleaved 2 of 5 patterns: each digit is encoded as 5 bars (2 wide, 3 narrow)
static DIGIT_PATTERNS: [[u8; 5]; 10] = [
    [0, 0, 1, 1, 0], // 0: NNWWN
    [1, 0, 0, 0, 1], // 1: WNNNW
    [0, 1, 0, 0, 1], // 2: NWNNW
    [1, 1, 0, 0, 0], // 3: WWNNN
    [0, 0, 1, 0, 1], // 4: NNWNW
    [1, 0, 1, 0, 0], // 5: WNWNN
    [0, 1, 1, 0, 0], // 6: NWWNN
    [0, 0, 0, 1, 1], // 7: NNNWW
    [1, 0, 0, 1, 0], // 8: WNNWN
    [0, 1, 0, 1, 0], // 9: NWNWN
];

pub fn encode(
    content: &str,
    height: i32,
    wide_bar_ratio: f64,
    narrow_bar: i32,
    print_check_digit: bool,
) -> Result<RgbaImage, String> {
    encode_with_caption(
        content,
        height,
        wide_bar_ratio,
        narrow_bar,
        print_check_digit,
    )
    .map(|(image, _)| image)
}

pub(crate) fn dot_width(count: usize, narrow: usize, wide: usize) -> u64 {
    // Each digit contributes two wide runs and three narrow ones.
    // The start and stop together add six narrow runs and one wide run.
    (6 * narrow + wide) as u64 + count as u64 * (2 * wide + 3 * narrow) as u64
}

pub(crate) fn encode_with_caption(
    content: &str,
    height: i32,
    wide_bar_ratio: f64,
    narrow_bar: i32,
    check_digit: bool,
) -> Result<(RgbaImage, String), String> {
    let mut digits: String = content.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return Err("Interleaved 2 of 5: no digits provided".to_string());
    }

    // The optional check weights the first input digit by three. Compute
    // it before adding the leading zero needed to interleave complete pairs.
    if check_digit {
        let sum = digits
            .bytes()
            .zip([3, 1].into_iter().cycle())
            .map(|(digit, weight)| u64::from(digit - b'0') * weight)
            .sum::<u64>();
        digits.push(char::from(b'0' + ((10 - sum % 10) % 10) as u8));
    }
    if !digits.len().is_multiple_of(2) {
        digits.insert(0, '0');
    }

    let (narrow, wide) = super::linear_widths(narrow_bar, wide_bar_ratio)?;
    let width = dot_width(digits.len(), narrow, wide);
    let height = height.max(1) as usize;
    super::check_dimensions(width, height as u64)?;
    let mut bm = BitMatrix::new(width as usize, 1);
    let mut pos = 0;

    // Start pattern: narrow bar, narrow space, narrow bar, narrow space
    bm.set_range(pos, narrow, true);
    pos += narrow;
    pos += narrow; // space
    bm.set_range(pos, narrow, true);
    pos += narrow;
    pos += narrow; // space

    // Encode pairs
    for pair in digits.as_bytes().as_chunks::<2>().0 {
        let bars = &DIGIT_PATTERNS[(pair[0] - b'0') as usize];
        let spaces = &DIGIT_PATTERNS[(pair[1] - b'0') as usize];

        for i in 0..5 {
            let bar_w = if bars[i] == 1 { wide } else { narrow };
            let space_w = if spaces[i] == 1 { wide } else { narrow };

            bm.set_range(pos, bar_w, true);
            pos += bar_w;
            pos += space_w; // space
        }
    }

    // Stop pattern: wide bar, narrow space, narrow bar
    bm.set_range(pos, wide, true);
    pos += wide;
    pos += narrow; // space
    bm.set_range(pos, narrow, true);

    Ok((bm.to_1d_image(1, height), digits))
}
