//! What is where in a file: the file divided into parts of equal length, each counted by
//! itself while the bytes come, and told as text, filler, dense bytes or something else.

use crate::protocol::{PartKind, Strip};

/// The most parts a file is divided into.
const MOST_PARTS: u64 = 512;
/// The shortest a part is. Fewer bytes say too little about what they are.
const SHORTEST_PART: u64 = 256;

/// What was counted of one part.
struct PartCount {
    length: u64,
    /// How often the most frequent value of a byte occurs.
    most_frequent: u64,
    /// How many bytes are printable characters of ASCII or white space of a text.
    printable: u64,
    /// How many bytes are control characters that a text does not hold, zeros among them.
    controls: u64,
    /// How many bits of information a byte holds.
    entropy: f64,
}

/// Divides a file and counts its parts as the bytes come.
pub struct StripCount {
    /// How long a part is.
    part_length: u64,
    /// How many parts there are. The last one takes everything that is left.
    parts: usize,
    /// The parts that are counted.
    counted: Vec<PartCount>,
    /// How often each value occurs in the part that is being read, and how long it is so far.
    histogram: [u64; 256],
    length: u64,
}

impl StripCount {
    /// For a file of `size` bytes, as the disk says before the reading. When the file turns
    /// out longer, its last part is longer; when shorter, there are fewer parts.
    pub fn new(size: u64) -> StripCount {
        let part_length = size.div_ceil(MOST_PARTS).max(SHORTEST_PART);
        // Rounded, so that a last part is never under half as long as the others.
        let parts = ((size + part_length / 2) / part_length).max(1);
        StripCount {
            part_length,
            parts: parts as usize,
            counted: Vec::new(),
            histogram: [0; 256],
            length: 0,
        }
    }

    /// Takes the next bytes of the file.
    pub fn take(&mut self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            let is_last = self.counted.len() + 1 == self.parts;
            let room = self.part_length - self.length.min(self.part_length);
            let taken = if is_last {
                bytes.len()
            } else {
                bytes.len().min(room as usize)
            };
            let (now, later) = bytes.split_at(taken);
            for byte in now {
                self.histogram[usize::from(*byte)] += 1;
            }
            self.length += taken as u64;
            bytes = later;
            if !is_last && self.length == self.part_length {
                self.end_part();
            }
        }
    }

    /// Counts up the part that was being read, and starts the next one.
    fn end_part(&mut self) {
        let is_of_text = |byte: usize| matches!(byte, 0x09 | 0x0a | 0x0c | 0x0d | 0x1b);
        let histogram = &self.histogram;
        let controls = (0..0x20usize)
            .chain([0x7f])
            .filter(|byte| !is_of_text(*byte))
            .map(|byte| histogram[byte])
            .sum();
        let printable = histogram[0x20..0x7f].iter().sum::<u64>()
            + (0..0x20usize)
                .filter(|byte| is_of_text(*byte))
                .map(|byte| histogram[byte])
                .sum::<u64>();
        self.counted.push(PartCount {
            length: self.length,
            most_frequent: histogram.iter().copied().max().unwrap_or(0),
            printable,
            controls,
            entropy: entropy_of(histogram, self.length),
        });
        self.histogram = [0; 256];
        self.length = 0;
    }

    /// The strip, once all bytes have come. `is_text` says that the whole file is text in
    /// UTF-8, where bytes beyond ASCII are characters too.
    pub fn finish(mut self, is_text: bool) -> Strip {
        if self.length > 0 {
            self.end_part();
        }
        Strip {
            part_length: self.part_length,
            parts: self
                .counted
                .iter()
                .map(|part| kind_of(part, is_text))
                .collect(),
        }
    }
}

/// Shannon's entropy of `length` bytes, by how often each value occurs among them.
fn entropy_of(histogram: &[u64; 256], length: u64) -> f64 {
    histogram
        .iter()
        .filter(|count| **count > 0)
        .map(|count| {
            let share = *count as f64 / length as f64;
            -share * share.log2()
        })
        .sum()
}

/// What the bytes of a part are, by what was counted of them.
fn kind_of(part: &PartCount, is_text: bool) -> PartKind {
    if part.most_frequent * 100 >= part.length * 95 {
        return PartKind::Filler;
    }
    let few_controls = part.controls * 50 < part.length;
    if few_controls && (is_text || part.printable * 100 >= part.length * 85) {
        return PartKind::Text;
    }
    // Even random bytes do not hold all 8 bits when there are few of them: 256 random bytes
    // come to about 7.2, and 1024 to about 7.8.
    let dense_from = match part.length {
        0..128 => return PartKind::Other,
        128..256 => 6.3,
        256..1024 => 6.9,
        1024..4096 => 7.6,
        _ => 7.8,
    };
    if part.entropy >= dense_from {
        PartKind::Dense
    } else {
        PartKind::Other
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The strip of `bytes`, taken in pieces of `piece` bytes.
    fn strip_of(bytes: &[u8], piece: usize, is_text: bool) -> Strip {
        let mut count = StripCount::new(bytes.len() as u64);
        for part in bytes.chunks(piece) {
            count.take(part);
        }
        count.finish(is_text)
    }

    /// Bytes that look random, the same at every run (xorshift).
    fn noise(length: usize) -> Vec<u8> {
        let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
        (0..length)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 32) as u8
            })
            .collect()
    }

    #[test]
    fn the_parts_of_a_file_are_told_apart() {
        let length = 128 * 1024;
        let mut bytes = b"A line of plain text.\n".repeat(length / 22 + 1);
        bytes.truncate(length);
        bytes.extend(vec![0; length]);
        bytes.extend(noise(length));
        // Numbers of four bytes, as a table has them: neither text nor packed.
        bytes.extend((0..length as u32 / 4).flat_map(|number| (number % 5000).to_le_bytes()));
        let strip = strip_of(&bytes, 1000, false);
        assert_eq!((strip.part_length, strip.parts.len()), (1024, 512));
        for (quarter, kind) in [
            PartKind::Text,
            PartKind::Filler,
            PartKind::Dense,
            PartKind::Other,
        ]
        .into_iter()
        .enumerate()
        {
            let of_kind = strip.parts[quarter * 128..(quarter + 1) * 128]
                .iter()
                .filter(|part| **part == kind)
                .count();
            assert!(of_kind >= 126, "{of_kind} of 128 are {kind:?}");
        }
        // The pieces the bytes come in do not matter.
        assert_eq!(strip_of(&bytes, 70_001, false), strip);
    }

    #[test]
    fn noise_is_dense_however_short_the_parts_are() {
        for length in [300, 4_000, 200_000, 1_000_000, 4_000_000] {
            let strip = strip_of(&noise(length), 4096, false);
            let dense = strip
                .parts
                .iter()
                .filter(|part| **part == PartKind::Dense)
                .count();
            assert!(
                dense * 100 >= strip.parts.len() * 95,
                "{length} bytes: {dense} of {}",
                strip.parts.len()
            );
        }
    }

    #[test]
    fn a_short_file_has_few_parts_and_an_empty_one_none() {
        assert!(strip_of(b"", 1, true).parts.is_empty());
        assert_eq!(strip_of(b"abc", 1, true).parts, [PartKind::Text]);
        // A rest shorter than half a part goes with the part before it.
        assert_eq!(strip_of(&[b'a', b'b'].repeat(180), 50, true).parts.len(), 1);
        assert_eq!(strip_of(&[b'a', b'b'].repeat(200), 50, true).parts.len(), 2);
    }

    #[test]
    fn letters_beyond_ascii_are_text_when_the_file_is() {
        let text = "日本語の文章です。".repeat(100);
        let strip = strip_of(text.as_bytes(), 100, true);
        assert!(strip.parts.iter().all(|part| *part == PartKind::Text));
    }

    #[test]
    fn a_file_that_grew_or_shrank_while_it_was_read_still_has_its_strip() {
        let mut grew = StripCount::new(512);
        grew.take(&b"ab".repeat(5_000));
        assert_eq!(grew.finish(true).parts.len(), 2);
        let mut shrank = StripCount::new(100_000);
        shrank.take(&b"ab".repeat(200));
        assert_eq!(shrank.finish(true).parts.len(), 2);
    }
}
