//! BLAKE3 in safe Rust: content and tagged digests (`spec/model.md` §3). Work package WP-001.
//!
//! The hash mode only (no key, no key derivation), 32 bytes of output,
//! incremental. The structure follows the BLAKE3 reference implementation
//! (`reference_impl/reference_impl.rs` in the BLAKE3 repository): a chunk
//! state for the current 1024-byte chunk and a stack of chaining values of
//! completed subtrees, merged eagerly so the stack holds one entry per set
//! bit of the chunk count. Portable and single-threaded; a faster
//! implementation may replace it as long as the function is unchanged.

use crate::Digest;

const OUT_LEN: usize = 32;
const BLOCK_LEN: usize = 64;
const CHUNK_LEN: usize = 1024;

const CHUNK_START: u32 = 1 << 0;
const CHUNK_END: u32 = 1 << 1;
const PARENT: u32 = 1 << 2;
const ROOT: u32 = 1 << 3;

const IV: [u32; 8] = [
    0x6A09_E667,
    0xBB67_AE85,
    0x3C6E_F372,
    0xA54F_F53A,
    0x510E_527F,
    0x9B05_688C,
    0x1F83_D9AB,
    0x5BE0_CD19,
];

/// Message schedule for each of BLAKE3's 7 rounds (pre-permuted from
/// `MSG_PERMUTATION` so `compress` reads `block` directly without permuting).
const MSG_SCHEDULE: [[usize; 16]; 7] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [2, 6, 3, 10, 7, 0, 4, 13, 1, 11, 12, 5, 9, 14, 15, 8],
    [3, 4, 10, 12, 13, 2, 7, 14, 6, 5, 9, 0, 11, 15, 8, 1],
    [10, 7, 12, 9, 14, 3, 13, 15, 4, 0, 11, 2, 5, 8, 1, 6],
    [12, 13, 9, 11, 15, 10, 14, 8, 7, 2, 5, 3, 0, 1, 6, 4],
    [9, 14, 11, 5, 8, 12, 15, 1, 13, 3, 0, 10, 2, 6, 4, 7],
    [11, 15, 5, 0, 1, 9, 8, 6, 14, 10, 2, 12, 3, 4, 7, 13],
];

/// Enough for 2^54 chunks, that is 2^64 bytes of input.
const MAX_DEPTH: usize = 54;

#[inline]
fn g(state: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize, mx: u32, my: u32) {
    state[a] = state[a].wrapping_add(state[b]).wrapping_add(mx);
    state[d] = (state[d] ^ state[a]).rotate_right(16);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] = (state[b] ^ state[c]).rotate_right(12);
    state[a] = state[a].wrapping_add(state[b]).wrapping_add(my);
    state[d] = (state[d] ^ state[a]).rotate_right(8);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] = (state[b] ^ state[c]).rotate_right(7);
}

#[inline]
fn round_with(state: &mut [u32; 16], m: &[u32; 16], s: &[usize; 16]) {
    // Columns.
    g(state, 0, 4, 8, 12, m[s[0]], m[s[1]]);
    g(state, 1, 5, 9, 13, m[s[2]], m[s[3]]);
    g(state, 2, 6, 10, 14, m[s[4]], m[s[5]]);
    g(state, 3, 7, 11, 15, m[s[6]], m[s[7]]);
    // Diagonals.
    g(state, 0, 5, 10, 15, m[s[8]], m[s[9]]);
    g(state, 1, 6, 11, 12, m[s[10]], m[s[11]]);
    g(state, 2, 7, 8, 13, m[s[12]], m[s[13]]);
    g(state, 3, 4, 9, 14, m[s[14]], m[s[15]]);
}

#[inline]
fn compress_cv(
    cv: &[u32; 8],
    block: &[u32; 16],
    counter: u64,
    block_len: u32,
    flags: u32,
) -> [u32; 8] {
    let mut state = [
        cv[0],
        cv[1],
        cv[2],
        cv[3],
        cv[4],
        cv[5],
        cv[6],
        cv[7],
        IV[0],
        IV[1],
        IV[2],
        IV[3],
        counter as u32,
        (counter >> 32) as u32,
        block_len,
        flags,
    ];
    round_with(&mut state, block, &MSG_SCHEDULE[0]);
    round_with(&mut state, block, &MSG_SCHEDULE[1]);
    round_with(&mut state, block, &MSG_SCHEDULE[2]);
    round_with(&mut state, block, &MSG_SCHEDULE[3]);
    round_with(&mut state, block, &MSG_SCHEDULE[4]);
    round_with(&mut state, block, &MSG_SCHEDULE[5]);
    round_with(&mut state, block, &MSG_SCHEDULE[6]);
    [
        state[0] ^ state[8],
        state[1] ^ state[9],
        state[2] ^ state[10],
        state[3] ^ state[11],
        state[4] ^ state[12],
        state[5] ^ state[13],
        state[6] ^ state[14],
        state[7] ^ state[15],
    ]
}

#[inline]
fn words_of(block: &[u8]) -> [u32; 16] {
    let mut out = [0u32; 16];
    for (w, b) in out.iter_mut().zip(block.chunks_exact(4)) {
        *w = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    }
    out
}

#[inline]
fn cv_to_bytes(words: [u32; 8]) -> [u8; OUT_LEN] {
    let mut out = [0u8; OUT_LEN];
    for (o, w) in out.chunks_exact_mut(4).zip(words) {
        o.copy_from_slice(&w.to_le_bytes());
    }
    out
}

/// A node not yet compressed: either the last block of a chunk or a parent.
/// It becomes a chaining value or, if it is the root, the output.
struct Output {
    cv: [u32; 8],
    block: [u32; 16],
    counter: u64,
    block_len: u32,
    flags: u32,
}

impl Output {
    #[inline]
    fn chaining_value(&self) -> [u32; 8] {
        compress_cv(&self.cv, &self.block, self.counter, self.block_len, self.flags)
    }

    #[inline]
    fn root_hash(&self) -> [u8; OUT_LEN] {
        cv_to_bytes(compress_cv(&self.cv, &self.block, 0, self.block_len, self.flags | ROOT))
    }
}

fn parent_output(left: &[u32; 8], right: &[u32; 8]) -> Output {
    let mut block = [0u32; 16];
    block[..8].copy_from_slice(left);
    block[8..].copy_from_slice(right);
    Output { cv: IV, block, counter: 0, block_len: BLOCK_LEN as u32, flags: PARENT }
}

#[derive(Clone, Debug)]
struct ChunkState {
    cv: [u32; 8],
    chunk_counter: u64,
    block: [u8; BLOCK_LEN],
    block_len: usize,
    blocks_compressed: usize,
}

impl ChunkState {
    #[inline]
    fn new(chunk_counter: u64) -> ChunkState {
        ChunkState {
            cv: IV,
            chunk_counter,
            block: [0; BLOCK_LEN],
            block_len: 0,
            blocks_compressed: 0,
        }
    }

    #[inline]
    fn len(&self) -> usize {
        BLOCK_LEN * self.blocks_compressed + self.block_len
    }

    #[inline]
    fn start_flag(&self) -> u32 {
        if self.blocks_compressed == 0 { CHUNK_START } else { 0 }
    }

    #[inline]
    fn update(&mut self, mut input: &[u8]) {
        while !input.is_empty() {
            // Compress a full block only once more input arrives: the last
            // block of a chunk is compressed with CHUNK_END (and maybe ROOT).
            if self.block_len == BLOCK_LEN {
                let words = words_of(&self.block);
                self.cv = compress_cv(
                    &self.cv,
                    &words,
                    self.chunk_counter,
                    BLOCK_LEN as u32,
                    self.start_flag(),
                );
                self.blocks_compressed += 1;
                self.block_len = 0;
            }
            // Fast path: compress full 64-byte blocks directly from `input`
            // without copying through `self.block` when more input follows.
            if self.block_len == 0 && input.len() > BLOCK_LEN {
                while input.len() > BLOCK_LEN {
                    let words = words_of(&input[..BLOCK_LEN]);
                    self.cv = compress_cv(
                        &self.cv,
                        &words,
                        self.chunk_counter,
                        BLOCK_LEN as u32,
                        self.start_flag(),
                    );
                    self.blocks_compressed += 1;
                    input = &input[BLOCK_LEN..];
                }
            }
            let take = (BLOCK_LEN - self.block_len).min(input.len());
            self.block[self.block_len..self.block_len + take].copy_from_slice(&input[..take]);
            self.block_len += take;
            input = &input[take..];
        }
    }

    #[inline]
    fn output(&self) -> Output {
        let mut padded = self.block;
        if self.block_len < BLOCK_LEN {
            padded[self.block_len..].fill(0);
        }
        Output {
            cv: self.cv,
            block: words_of(&padded),
            counter: self.chunk_counter,
            block_len: self.block_len as u32,
            flags: self.start_flag() | CHUNK_END,
        }
    }
}

/// Incremental BLAKE3 in the hash mode with 32 bytes of output.
///
/// Feeding the input in any split gives the same digest as one call.
#[derive(Clone, Debug)]
pub struct Hasher {
    chunk: ChunkState,
    cv_stack: [[u32; 8]; MAX_DEPTH],
    cv_stack_len: usize,
}

impl Default for Hasher {
    fn default() -> Hasher {
        Hasher::new()
    }
}

impl Hasher {
    pub fn new() -> Hasher {
        Hasher { chunk: ChunkState::new(0), cv_stack: [[0; 8]; MAX_DEPTH], cv_stack_len: 0 }
    }

    fn push_cv(&mut self, cv: [u32; 8]) {
        debug_assert!(self.cv_stack_len < MAX_DEPTH, "BLAKE3: input exceeds 2^64 bytes");
        self.cv_stack[self.cv_stack_len] = cv;
        self.cv_stack_len += 1;
    }

    fn pop_cv(&mut self) -> [u32; 8] {
        self.cv_stack_len -= 1;
        self.cv_stack[self.cv_stack_len]
    }

    /// Adds the chaining value of a completed chunk, merging every subtree
    /// it completes. `total_chunks` counts chunks completed so far,
    /// including this one: each trailing zero bit is one merge.
    fn add_chunk_cv(&mut self, mut cv: [u32; 8], mut total_chunks: u64) {
        while total_chunks & 1 == 0 {
            cv = parent_output(&self.pop_cv(), &cv).chaining_value();
            total_chunks >>= 1;
        }
        self.push_cv(cv);
    }

    /// Feeds more input.
    pub fn update(&mut self, mut input: &[u8]) -> &mut Self {
        while !input.is_empty() {
            // Finish a full chunk only once more input arrives: the last
            // chunk may be the root.
            if self.chunk.len() == CHUNK_LEN {
                let cv = self.chunk.output().chaining_value();
                let total_chunks = self.chunk.chunk_counter + 1;
                self.add_chunk_cv(cv, total_chunks);
                self.chunk = ChunkState::new(total_chunks);
            }
            let take = (CHUNK_LEN - self.chunk.len()).min(input.len());
            self.chunk.update(&input[..take]);
            input = &input[take..];
        }
        self
    }

    /// The digest of everything fed so far. The hasher is unchanged and may
    /// be fed more.
    pub fn finalize(&self) -> Digest {
        let mut output = self.chunk.output();
        for left in self.cv_stack[..self.cv_stack_len].iter().rev() {
            output = parent_output(left, &output.chaining_value());
        }
        Digest(output.root_hash())
    }
}

/// The tag of an edit set's basis: `H("slip.basis.v1", list<Basis>)`, the
/// shards an edit set was reduced from (§3, `spec/edits.md` §6).
pub const BASIS_TAG: &str = "slip.basis.v1";

/// The content digest of a byte string: `BLAKE3(bytes)` (§3).
pub fn content_digest(bytes: &[u8]) -> Digest {
    if bytes.len() <= BLOCK_LEN {
        let mut block = [0u8; BLOCK_LEN];
        block[..bytes.len()].copy_from_slice(bytes);
        let words = words_of(&block);
        return Digest(cv_to_bytes(compress_cv(
            &IV,
            &words,
            0,
            bytes.len() as u32,
            CHUNK_START | CHUNK_END | ROOT,
        )));
    }
    if bytes.len() <= CHUNK_LEN {
        let mut chunk = ChunkState::new(0);
        chunk.update(bytes);
        return Digest(chunk.output().root_hash());
    }
    Hasher::new().update(bytes).finalize()
}

/// The tagged digest of an encoded value: `BLAKE3(tag ‖ 0x00 ‖ encoded)`
/// (§3). `tag` must be one of the registered ASCII tags; one holding a NUL
/// byte would make the separator ambiguous, and is a programming error.
pub fn tagged_digest(tag: &str, encoded: &[u8]) -> Digest {
    let tb = tag.as_bytes();
    assert!(
        tb.iter().all(|&b| b != 0 && b < 0x80),
        "tagged_digest: tag {tag:?} is not ASCII without NUL"
    );
    let total = tb.len() + 1 + encoded.len();
    if total <= BLOCK_LEN {
        let mut block = [0u8; BLOCK_LEN];
        block[..tb.len()].copy_from_slice(tb);
        // `block[tb.len()]` is already 0 (the NUL separator).
        block[tb.len() + 1..total].copy_from_slice(encoded);
        let words = words_of(&block);
        return Digest(cv_to_bytes(compress_cv(
            &IV,
            &words,
            0,
            total as u32,
            CHUNK_START | CHUNK_END | ROOT,
        )));
    }
    if total <= CHUNK_LEN {
        let mut chunk = ChunkState::new(0);
        chunk.update(tb);
        chunk.update(&[0]);
        chunk.update(encoded);
        return Digest(chunk.output().root_hash());
    }
    Hasher::new().update(tb).update(&[0]).update(encoded).finalize()
}
