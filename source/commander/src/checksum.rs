//! The checksums of a stream of bytes: CRC-32, MD5, SHA-1, SHA-256 and SHA-512, each taking
//! the bytes a piece at a time. They are written out here, so that the Commander needs no
//! crate for them and no program of the system, which has other ones from machine to machine.
//! The tests hold them to the values other programs give for the same bytes.

use std::thread;

use crate::protocol::Checksums;

/// The five checksums of one stream, while its bytes come.
pub struct Running {
    crc32: Crc32,
    md5: Md5,
    sha1: Sha1,
    sha256: Sha256,
    sha512: Sha512,
}

impl Running {
    /// The checksums of no bytes yet.
    pub fn start() -> Running {
        Running {
            crc32: Crc32::start(),
            md5: Md5::start(),
            sha1: Sha1::start(),
            sha256: Sha256::start(),
            sha512: Sha512::start(),
        }
    }

    /// Takes the next bytes of the stream. Each checksum is worked out on a thread of its own:
    /// together they are most of the work of reading a file through, and none needs another.
    pub fn take(&mut self, bytes: &[u8]) {
        thread::scope(|scope| {
            scope.spawn(|| self.crc32.take(bytes));
            scope.spawn(|| self.md5.take(bytes));
            scope.spawn(|| self.sha1.take(bytes));
            scope.spawn(|| self.sha256.take(bytes));
            self.sha512.take(bytes);
        });
    }

    /// The checksums of all the bytes that were taken, each as hex digits in lower case.
    pub fn finish(self) -> Checksums {
        Checksums {
            crc32: self.crc32.finish(),
            md5: self.md5.finish(),
            sha1: self.sha1.finish(),
            sha256: self.sha256.finish(),
            sha512: self.sha512.finish(),
        }
    }
}

/// The bytes as hex digits in lower case, two for each.
fn hex(bytes: impl Iterator<Item = u8>) -> String {
    bytes.map(|byte| format!("{byte:02x}")).collect()
}

/// Which byte of a number is written first.
enum Order {
    HighFirst,
    LowFirst,
}

/// Bytes gathered into blocks of `N`, the way MD5 and the SHA family take a message.
struct Blocks<const N: usize> {
    /// The bytes of a block that is not full yet.
    waiting: [u8; N],
    /// How many of them there are.
    filled: usize,
    /// How many bytes came in all.
    length: u64,
}

impl<const N: usize> Blocks<N> {
    fn start() -> Blocks<N> {
        Blocks {
            waiting: [0; N],
            filled: 0,
            length: 0,
        }
    }

    /// Takes `bytes`, and gives each block that is full to `digest`.
    fn take(&mut self, mut bytes: &[u8], mut digest: impl FnMut(&[u8; N])) {
        self.length = self.length.wrapping_add(bytes.len() as u64);
        while !bytes.is_empty() {
            // A whole block is taken where it lies, without a copy.
            if self.filled == 0 {
                if let Some((block, rest)) = bytes.split_first_chunk::<N>() {
                    digest(block);
                    bytes = rest;
                    continue;
                }
            }
            let taken = (N - self.filled).min(bytes.len());
            self.waiting[self.filled..self.filled + taken].copy_from_slice(&bytes[..taken]);
            self.filled += taken;
            bytes = &bytes[taken..];
            if self.filled == N {
                digest(&self.waiting);
                self.filled = 0;
            }
        }
    }

    /// Ends the message the way these checksums end one: a 1 bit, zeros up to the last
    /// `length_bytes` bytes of a block, and in those the length of the message in bits.
    fn end(&mut self, length_bytes: usize, order: Order, digest: impl FnMut(&[u8; N])) {
        let bits = u128::from(self.length) * 8;
        let used = (self.filled + 1 + length_bytes) % N;
        let zeros = (N - used) % N;
        let mut ending = vec![0x80];
        ending.resize(1 + zeros, 0);
        match order {
            Order::HighFirst => ending.extend_from_slice(&bits.to_be_bytes()[16 - length_bytes..]),
            Order::LowFirst => ending.extend_from_slice(&bits.to_le_bytes()[..length_bytes]),
        }
        self.take(&ending, digest);
    }
}

/// CRC-32 as zip, gzip and PNG count it (the polynomial of IEEE 802.3, its bits turned round).
struct Crc32 {
    /// What each value of a byte does to the checksum.
    table: [u32; 256],
    /// The checksum so far, with every bit turned over.
    value: u32,
}

impl Crc32 {
    fn start() -> Crc32 {
        let mut table = [0u32; 256];
        for (byte, entry) in table.iter_mut().enumerate() {
            let mut value = byte as u32;
            for _ in 0..8 {
                value = if value & 1 == 1 {
                    0xedb8_8320 ^ (value >> 1)
                } else {
                    value >> 1
                };
            }
            *entry = value;
        }
        Crc32 {
            table,
            value: u32::MAX,
        }
    }

    fn take(&mut self, bytes: &[u8]) {
        for byte in bytes {
            let entry = (self.value ^ u32::from(*byte)) & 0xff;
            self.value = self.table[entry as usize] ^ (self.value >> 8);
        }
    }

    fn finish(self) -> String {
        format!("{:08x}", !self.value)
    }
}

/// MD5 (RFC 1321).
struct Md5 {
    state: [u32; 4],
    blocks: Blocks<64>,
}

/// How far MD5 turns a word in each step: a row for each of its four rounds.
const MD5_TURNS: [[u32; 4]; 4] = [
    [7, 12, 17, 22],
    [5, 9, 14, 20],
    [4, 11, 16, 23],
    [6, 10, 15, 21],
];

/// What MD5 adds in each step: the sines of 1 to 64, as the RFC gives them.
const MD5_SINES: [u32; 64] = [
    0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
    0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
    0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
    0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
    0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
    0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
    0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
    0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
];

impl Md5 {
    fn start() -> Md5 {
        Md5 {
            state: [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476],
            blocks: Blocks::start(),
        }
    }

    fn take(&mut self, bytes: &[u8]) {
        let state = &mut self.state;
        self.blocks.take(bytes, |block| md5_block(state, block));
    }

    fn finish(mut self) -> String {
        let state = &mut self.state;
        self.blocks
            .end(8, Order::LowFirst, |block| md5_block(state, block));
        hex(self.state.iter().flat_map(|word| word.to_le_bytes()))
    }
}

fn md5_block(state: &mut [u32; 4], block: &[u8; 64]) {
    let mut words = [0u32; 16];
    for (word, bytes) in words.iter_mut().zip(block.as_chunks::<4>().0) {
        *word = u32::from_le_bytes(*bytes);
    }
    let [mut a, mut b, mut c, mut d] = *state;
    for step in 0..64 {
        // Each round mixes three of the four words its own way, and takes the words of the
        // block in its own order.
        let (mixed, word) = match step / 16 {
            0 => ((b & c) | (!b & d), step),
            1 => ((d & b) | (!d & c), (5 * step + 1) % 16),
            2 => (b ^ c ^ d, (3 * step + 5) % 16),
            _ => (c ^ (b | !d), (7 * step) % 16),
        };
        let turned = a
            .wrapping_add(mixed)
            .wrapping_add(MD5_SINES[step])
            .wrapping_add(words[word])
            .rotate_left(MD5_TURNS[step / 16][step % 4]);
        (a, d, c, b) = (d, c, b, b.wrapping_add(turned));
    }
    for (kept, new) in state.iter_mut().zip([a, b, c, d]) {
        *kept = kept.wrapping_add(new);
    }
}

/// SHA-1 (FIPS 180-4).
struct Sha1 {
    state: [u32; 5],
    blocks: Blocks<64>,
}

impl Sha1 {
    fn start() -> Sha1 {
        Sha1 {
            state: [
                0x6745_2301,
                0xefcd_ab89,
                0x98ba_dcfe,
                0x1032_5476,
                0xc3d2_e1f0,
            ],
            blocks: Blocks::start(),
        }
    }

    fn take(&mut self, bytes: &[u8]) {
        let state = &mut self.state;
        self.blocks.take(bytes, |block| sha1_block(state, block));
    }

    fn finish(mut self) -> String {
        let state = &mut self.state;
        self.blocks
            .end(8, Order::HighFirst, |block| sha1_block(state, block));
        hex(self.state.iter().flat_map(|word| word.to_be_bytes()))
    }
}

fn sha1_block(state: &mut [u32; 5], block: &[u8; 64]) {
    let mut words = [0u32; 80];
    for (word, bytes) in words.iter_mut().zip(block.as_chunks::<4>().0) {
        *word = u32::from_be_bytes(*bytes);
    }
    for at in 16..80 {
        words[at] =
            (words[at - 3] ^ words[at - 8] ^ words[at - 14] ^ words[at - 16]).rotate_left(1);
    }
    let [mut a, mut b, mut c, mut d, mut e] = *state;
    for (at, word) in words.iter().enumerate() {
        // Twenty steps for each of four ways of mixing, each with a constant of its own.
        let (mixed, constant): (u32, u32) = match at / 20 {
            0 => ((b & c) | (!b & d), 0x5a82_7999),
            1 => (b ^ c ^ d, 0x6ed9_eba1),
            2 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
            _ => (b ^ c ^ d, 0xca62_c1d6),
        };
        let next = a
            .rotate_left(5)
            .wrapping_add(mixed)
            .wrapping_add(e)
            .wrapping_add(constant)
            .wrapping_add(*word);
        (a, b, c, d, e) = (next, a, b.rotate_left(30), c, d);
    }
    for (kept, new) in state.iter_mut().zip([a, b, c, d, e]) {
        *kept = kept.wrapping_add(new);
    }
}

/// SHA-256 (FIPS 180-4).
struct Sha256 {
    state: [u32; 8],
    blocks: Blocks<64>,
}

/// What SHA-256 starts from: the square roots of the first 8 primes, the 32 bits after the
/// point.
const SHA256_START: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

/// What SHA-256 adds in each step: the cube roots of the first 64 primes, the 32 bits after
/// the point.
const SHA256_ROOTS: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

impl Sha256 {
    fn start() -> Sha256 {
        Sha256 {
            state: SHA256_START,
            blocks: Blocks::start(),
        }
    }

    fn take(&mut self, bytes: &[u8]) {
        let state = &mut self.state;
        self.blocks.take(bytes, |block| sha256_block(state, block));
    }

    fn finish(mut self) -> String {
        let state = &mut self.state;
        self.blocks
            .end(8, Order::HighFirst, |block| sha256_block(state, block));
        hex(self.state.iter().flat_map(|word| word.to_be_bytes()))
    }
}

fn sha256_block(state: &mut [u32; 8], block: &[u8; 64]) {
    let mut words = [0u32; 64];
    for (word, bytes) in words.iter_mut().zip(block.as_chunks::<4>().0) {
        *word = u32::from_be_bytes(*bytes);
    }
    for at in 16..64 {
        let early = words[at - 15];
        let late = words[at - 2];
        let from_early = early.rotate_right(7) ^ early.rotate_right(18) ^ (early >> 3);
        let from_late = late.rotate_right(17) ^ late.rotate_right(19) ^ (late >> 10);
        words[at] = words[at - 16]
            .wrapping_add(from_early)
            .wrapping_add(words[at - 7])
            .wrapping_add(from_late);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (word, root) in words.iter().zip(SHA256_ROOTS) {
        let of_e = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
        let chosen = (e & f) ^ (!e & g);
        let first = h
            .wrapping_add(of_e)
            .wrapping_add(chosen)
            .wrapping_add(root)
            .wrapping_add(*word);
        let of_a = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
        let majority = (a & b) ^ (a & c) ^ (b & c);
        let second = of_a.wrapping_add(majority);
        (a, b, c, d, e, f, g, h) = (
            first.wrapping_add(second),
            a,
            b,
            c,
            d.wrapping_add(first),
            e,
            f,
            g,
        );
    }
    for (kept, new) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *kept = kept.wrapping_add(new);
    }
}

/// SHA-512 (FIPS 180-4): as SHA-256, with words and blocks twice as long and 80 steps.
struct Sha512 {
    state: [u64; 8],
    blocks: Blocks<128>,
}

/// What SHA-512 starts from: the square roots of the first 8 primes, the 64 bits after the
/// point.
const SHA512_START: [u64; 8] = [
    0x6a09e667f3bcc908,
    0xbb67ae8584caa73b,
    0x3c6ef372fe94f82b,
    0xa54ff53a5f1d36f1,
    0x510e527fade682d1,
    0x9b05688c2b3e6c1f,
    0x1f83d9abfb41bd6b,
    0x5be0cd19137e2179,
];

/// What SHA-512 adds in each step: the cube roots of the first 80 primes, the 64 bits after
/// the point.
const SHA512_ROOTS: [u64; 80] = [
    0x428a2f98d728ae22,
    0x7137449123ef65cd,
    0xb5c0fbcfec4d3b2f,
    0xe9b5dba58189dbbc,
    0x3956c25bf348b538,
    0x59f111f1b605d019,
    0x923f82a4af194f9b,
    0xab1c5ed5da6d8118,
    0xd807aa98a3030242,
    0x12835b0145706fbe,
    0x243185be4ee4b28c,
    0x550c7dc3d5ffb4e2,
    0x72be5d74f27b896f,
    0x80deb1fe3b1696b1,
    0x9bdc06a725c71235,
    0xc19bf174cf692694,
    0xe49b69c19ef14ad2,
    0xefbe4786384f25e3,
    0x0fc19dc68b8cd5b5,
    0x240ca1cc77ac9c65,
    0x2de92c6f592b0275,
    0x4a7484aa6ea6e483,
    0x5cb0a9dcbd41fbd4,
    0x76f988da831153b5,
    0x983e5152ee66dfab,
    0xa831c66d2db43210,
    0xb00327c898fb213f,
    0xbf597fc7beef0ee4,
    0xc6e00bf33da88fc2,
    0xd5a79147930aa725,
    0x06ca6351e003826f,
    0x142929670a0e6e70,
    0x27b70a8546d22ffc,
    0x2e1b21385c26c926,
    0x4d2c6dfc5ac42aed,
    0x53380d139d95b3df,
    0x650a73548baf63de,
    0x766a0abb3c77b2a8,
    0x81c2c92e47edaee6,
    0x92722c851482353b,
    0xa2bfe8a14cf10364,
    0xa81a664bbc423001,
    0xc24b8b70d0f89791,
    0xc76c51a30654be30,
    0xd192e819d6ef5218,
    0xd69906245565a910,
    0xf40e35855771202a,
    0x106aa07032bbd1b8,
    0x19a4c116b8d2d0c8,
    0x1e376c085141ab53,
    0x2748774cdf8eeb99,
    0x34b0bcb5e19b48a8,
    0x391c0cb3c5c95a63,
    0x4ed8aa4ae3418acb,
    0x5b9cca4f7763e373,
    0x682e6ff3d6b2b8a3,
    0x748f82ee5defb2fc,
    0x78a5636f43172f60,
    0x84c87814a1f0ab72,
    0x8cc702081a6439ec,
    0x90befffa23631e28,
    0xa4506cebde82bde9,
    0xbef9a3f7b2c67915,
    0xc67178f2e372532b,
    0xca273eceea26619c,
    0xd186b8c721c0c207,
    0xeada7dd6cde0eb1e,
    0xf57d4f7fee6ed178,
    0x06f067aa72176fba,
    0x0a637dc5a2c898a6,
    0x113f9804bef90dae,
    0x1b710b35131c471b,
    0x28db77f523047d84,
    0x32caab7b40c72493,
    0x3c9ebe0a15c9bebc,
    0x431d67c49c100d4c,
    0x4cc5d4becb3e42b6,
    0x597f299cfc657e2a,
    0x5fcb6fab3ad6faec,
    0x6c44198c4a475817,
];

impl Sha512 {
    fn start() -> Sha512 {
        Sha512 {
            state: SHA512_START,
            blocks: Blocks::start(),
        }
    }

    fn take(&mut self, bytes: &[u8]) {
        let state = &mut self.state;
        self.blocks.take(bytes, |block| sha512_block(state, block));
    }

    fn finish(mut self) -> String {
        let state = &mut self.state;
        self.blocks
            .end(16, Order::HighFirst, |block| sha512_block(state, block));
        hex(self.state.iter().flat_map(|word| word.to_be_bytes()))
    }
}

fn sha512_block(state: &mut [u64; 8], block: &[u8; 128]) {
    let mut words = [0u64; 80];
    for (word, bytes) in words.iter_mut().zip(block.as_chunks::<8>().0) {
        *word = u64::from_be_bytes(*bytes);
    }
    for at in 16..80 {
        let early = words[at - 15];
        let late = words[at - 2];
        let from_early = early.rotate_right(1) ^ early.rotate_right(8) ^ (early >> 7);
        let from_late = late.rotate_right(19) ^ late.rotate_right(61) ^ (late >> 6);
        words[at] = words[at - 16]
            .wrapping_add(from_early)
            .wrapping_add(words[at - 7])
            .wrapping_add(from_late);
    }
    let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
    for (word, root) in words.iter().zip(SHA512_ROOTS) {
        let of_e = e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41);
        let chosen = (e & f) ^ (!e & g);
        let first = h
            .wrapping_add(of_e)
            .wrapping_add(chosen)
            .wrapping_add(root)
            .wrapping_add(*word);
        let of_a = a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39);
        let majority = (a & b) ^ (a & c) ^ (b & c);
        let second = of_a.wrapping_add(majority);
        (a, b, c, d, e, f, g, h) = (
            first.wrapping_add(second),
            a,
            b,
            c,
            d.wrapping_add(first),
            e,
            f,
            g,
        );
    }
    for (kept, new) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
        *kept = kept.wrapping_add(new);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The checksums of `bytes`, taken `piece` bytes at a time.
    fn of(bytes: &[u8], piece: usize) -> Checksums {
        let mut running = Running::start();
        for part in bytes.chunks(piece) {
            running.take(part);
        }
        running.finish()
    }

    // The values these tests expect are those Python's hashlib and zlib give for the same
    // bytes.

    #[test]
    fn nothing_has_checksums_too() {
        assert_eq!(
            of(b"", 1),
            Checksums {
                crc32: "00000000".into(),
                md5: "d41d8cd98f00b204e9800998ecf8427e".into(),
                sha1: "da39a3ee5e6b4b0d3255bfef95601890afd80709".into(),
                sha256: "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855".into(),
                sha512: "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce\
                     47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e"
                    .into(),
            }
        );
    }

    #[test]
    fn three_letters_have_the_checksums_the_standards_give() {
        assert_eq!(
            of(b"abc", 64),
            Checksums {
                crc32: "352441c2".into(),
                md5: "900150983cd24fb0d6963f7d28e17f72".into(),
                sha1: "a9993e364706816aba3e25717850c26c9cd0d89d".into(),
                sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
                sha512: "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a\
                     2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
                    .into(),
            }
        );
    }

    #[test]
    fn a_sentence_has_the_checksums_other_programs_give() {
        let sentence = b"The quick brown fox jumps over the lazy dog";
        assert_eq!(
            of(sentence, 64),
            Checksums {
                crc32: "414fa339".into(),
                md5: "9e107d9d372bb6826bd81d3542a419d6".into(),
                sha1: "2fd4e1c67a2d28fced849ee1bb76e7391b93eb12".into(),
                sha256: "d7a8fbb307d7809469ca9abcb0082e4f8d5651e46d3cdb762d02d0bf37c9e592".into(),
                sha512: "07e547d9586f6a73f73fbac0435ed76951218fb7d0c8d788a309d785436bbb64\
                     2e93a252a954f23912547d1e8a3b5ed6e1bfd7097821233fa0538f3db854fee6"
                    .into(),
            }
        );
    }

    #[test]
    fn a_message_that_ends_in_a_second_block_is_ended_there() {
        // 56 bytes leave no room for the length in the first block of 64.
        let message = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
        assert_eq!(
            of(message, 64),
            Checksums {
                crc32: "171a3f5f".into(),
                md5: "8215ef0796a20bcaaae116d3876c664a".into(),
                sha1: "84983e441c3bd26ebaae4aa1f95129e5e54670f1".into(),
                sha256: "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1".into(),
                sha512: "204a8fc6dda82f0a0ced7beb8e08a41657c16ef468b228a8279be331a703c335\
                     96fd15c13b1b07f9aa1d3bea57789ca031ad85c7a71dd70354ec631238ca3445"
                    .into(),
            }
        );
    }

    #[test]
    fn the_pieces_the_bytes_come_in_do_not_matter() {
        let million = vec![b'a'; 1_000_000];
        let expected = Checksums {
            crc32: "dc25bfbc".into(),
            md5: "7707d6ae4e027c70eea2a935c2296f21".into(),
            sha1: "34aa973cd4c4daa4f61eeb2bdbad27316534016f".into(),
            sha256: "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0".into(),
            sha512: "e718483d0ce769644e2e42c7bc15b4638e1f98b13b2044285632a803afa973eb\
                     de0ff244877ea60a4cb0432ce577c31beb009c5c2c49aa2e4eadb217ad8cc09b"
                .into(),
        };
        // Whole at once, and in pieces that end inside a block.
        for piece in [1_000_000, 65_537, 4099] {
            assert_eq!(of(&million, piece), expected, "in pieces of {piece}");
        }
    }

    #[test]
    fn every_length_around_a_block_is_ended_right() {
        // Whole and in pieces, the checksums are the same for every length at which the
        // ending goes over into another block: of 64 bytes, and of 128 for SHA-512.
        let bytes_of =
            |length: usize| -> Vec<u8> { (0..length).map(|at| (at * 7 % 251) as u8).collect() };
        for length in 0..300 {
            let bytes = bytes_of(length);
            assert_eq!(of(&bytes, 61), of(&bytes, 1000), "length {length}");
        }
        // And byte by byte, for the lengths right at those places.
        for length in [55, 56, 63, 64, 65, 111, 112, 119, 120, 127, 128, 129] {
            let bytes = bytes_of(length);
            assert_eq!(of(&bytes, 1), of(&bytes, 1000), "length {length}");
        }
    }
}
