//! Associative non-commutative sequence hash over `SL_2(F_p)` for list Merkle
//! trees (`spec/digest.md` "The tree digest", WP-185).
//!
//! A list hole in a holed digest must hash identically regardless of how many
//! elements (`0`, `1`, `2`, ...) stand in the hole, while a spine stores only
//! `O(log n)` sibling summaries of the list's balanced binary Merkle tree.
//! Because pre-image and post-image lists can have different lengths, their
//! unholed binary Merkle trees split unmodified segments at different indices.
//! Combining list subtrees by matrix multiplication in `SL_2(F_p)` (`p = 2^127 - 1`)
//! makes the summary of any contiguous unmodified segment associative and
//! independent of the tree's split boundaries, while preserving element order
//! (`SL_2(F_p)` is non-abelian) and cryptographic collision resistance
//! (`|SL_2(F_p)| = p(p^2 - 1) ~ 2^381`).

use slip_model::Digest;
use slip_model::hash::tagged_digest;
use slip_model::wire::{Decoder, Encoder, Error};

/// The 12th Mersenne prime `p = 2^127 - 1`.
pub(crate) const P: u128 = (1u128 << 127) - 1;

const SL2_TAG_A: &str = "slip.tree.sl2.a.v1";
const SL2_TAG_B: &str = "slip.tree.sl2.b.v1";

/// A `2 x 2` matrix `[[a, b], [c, d]]` in `SL_2(F_p)` (`ad - bc == 1 (mod p)`),
/// with each entry reduced to `[0, P - 1]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Sl2 {
    pub a: u128,
    pub b: u128,
    pub c: u128,
    pub d: u128,
}

impl Sl2 {
    /// The identity matrix `[[1, 0], [0, 1]]` (empty list / empty segment).
    pub const IDENTITY: Sl2 = Sl2 { a: 1, b: 0, c: 0, d: 1 };

    /// Maps a 32-byte digest deterministically to a pseudorandom matrix in
    /// `SL_2(F_p)` via the Bruhat/LU decomposition:
    ///
    /// ```text
    /// [[1, u], [0, 1]] * [[1, 0], [v, 1]] * [[1, w], [0, 1]]
    ///   = [[1 + uv, u + w + uvw], [v, 1 + vw]]
    /// ```
    ///
    /// Every matrix has determinant `1 (mod p)` identically, requires no
    /// modular inversion, and with `v in [1, P - 1]` is a bijection onto
    /// `{M in SL_2(F_p) : c != 0}` (size `p^2 (p - 1) ~ 2^381`).
    #[allow(
        clippy::many_single_char_names,
        reason = "standard 2x2 matrix entries (a,b,c,d) and Bruhat parameters (u,v,w)"
    )]
    pub fn from_digest(digest: &Digest) -> Sl2 {
        let ha = tagged_digest(SL2_TAG_A, digest.as_bytes());
        let hb = tagged_digest(SL2_TAG_B, digest.as_bytes());
        let ab = ha.as_bytes();
        let bb = hb.as_bytes();
        let u = reduce_127(u128::from_le_bytes(ab[0..16].try_into().unwrap_or([0; 16])));
        let v_raw = reduce_127(u128::from_le_bytes(ab[16..32].try_into().unwrap_or([0; 16])));
        // Ensure `v != 0` so no leaf can ever be upper-triangular or identity.
        let v = if v_raw == 0 { 1 } else { v_raw };
        let w = reduce_127(u128::from_le_bytes(bb[0..16].try_into().unwrap_or([0; 16])));

        let uv = mul_mod(u, v);
        let vw = mul_mod(v, w);
        let uvw = mul_mod(uv, w);
        let a = add_mod(1, uv);
        let b = add_mod(add_mod(u, w), uvw);
        let c = v;
        let d = add_mod(1, vw);
        Sl2 { a, b, c, d }
    }

    /// Associative, non-commutative matrix product `self * rhs (mod P)`.
    #[inline]
    #[must_use]
    pub fn mul(&self, rhs: &Sl2) -> Sl2 {
        Sl2 {
            a: add_mod(mul_mod(self.a, rhs.a), mul_mod(self.b, rhs.c)),
            b: add_mod(mul_mod(self.a, rhs.b), mul_mod(self.b, rhs.d)),
            c: add_mod(mul_mod(self.c, rhs.a), mul_mod(self.d, rhs.c)),
            d: add_mod(mul_mod(self.c, rhs.b), mul_mod(self.d, rhs.d)),
        }
    }

    /// Checks that all entries are canonical (`< P`) and `det(self) == 1 (mod P)`.
    pub fn is_valid(&self) -> bool {
        if self.a >= P || self.b >= P || self.c >= P || self.d >= P {
            return false;
        }
        let ad = mul_mod(self.a, self.d);
        let bc = mul_mod(self.b, self.c);
        sub_mod(ad, bc) == 1
    }

    /// Canonical 64-byte encoding (four 16-byte little-endian field elements).
    pub fn to_bytes(&self) -> [u8; 64] {
        let mut out = [0u8; 64];
        out[0..16].copy_from_slice(&self.a.to_le_bytes());
        out[16..32].copy_from_slice(&self.b.to_le_bytes());
        out[32..48].copy_from_slice(&self.c.to_le_bytes());
        out[48..64].copy_from_slice(&self.d.to_le_bytes());
        out
    }

    /// Decodes from 64 bytes, validating canonical range and `det == 1`.
    pub fn from_bytes(bytes: &[u8; 64]) -> Option<Sl2> {
        let m = Sl2 {
            a: u128::from_le_bytes(bytes[0..16].try_into().ok()?),
            b: u128::from_le_bytes(bytes[16..32].try_into().ok()?),
            c: u128::from_le_bytes(bytes[32..48].try_into().ok()?),
            d: u128::from_le_bytes(bytes[48..64].try_into().ok()?),
        };
        m.is_valid().then_some(m)
    }

    pub fn encode(&self, enc: &mut Encoder) {
        for b in self.to_bytes() {
            enc.u8(b);
        }
    }

    pub fn decode(dec: &mut Decoder<'_>) -> Result<Sl2, Error> {
        let at = dec.offset();
        let mut raw = [0u8; 64];
        for slot in &mut raw {
            *slot = dec.u8()?;
        }
        Sl2::from_bytes(&raw).ok_or_else(|| {
            Error::new(slip_model::wire::ErrorKind::Malformed, at, "invalid SL_2(F_p) matrix")
        })
    }
}

/// Reduces an arbitrary `u128` modulo `P = 2^127 - 1`.
#[inline]
fn reduce_127(x: u128) -> u128 {
    let r = (x & P) + (x >> 127);
    if r >= P { r - P } else { r }
}

/// `(a + b) mod P` for `a, b < P`.
#[inline]
pub(crate) fn add_mod(a: u128, b: u128) -> u128 {
    let s = a + b;
    let r = (s & P) + (s >> 127);
    if r >= P { r - P } else { r }
}

/// `(a - b) mod P` for `a, b < P`.
#[inline]
pub(crate) fn sub_mod(a: u128, b: u128) -> u128 {
    if a >= b { a - b } else { P - (b - a) }
}

/// `(a * b) mod P` for `a, b < P`, using exact overflow-free 64-bit limbs.
#[inline]
pub(crate) fn mul_mod(a: u128, b: u128) -> u128 {
    const MASK64: u128 = u64::MAX as u128;
    const MASK63: u128 = (1u128 << 63) - 1;

    let a1 = a >> 64;
    let a0 = a & MASK64;
    let b1 = b >> 64;
    let b0 = b & MASK64;

    // `a1 * b1 < 2^126`, and `2^128 == 2 (mod P)`.
    let hi_raw = (a1 * b1) << 1;
    let hi = if hi_raw >= P { hi_raw - P } else { hi_raw };

    // For `x < 2^127`: `x * 2^64 == ((x & (2^63 - 1)) << 64) + (x >> 63) (mod P)`.
    let m1 = a1 * b0;
    let m1_s = ((m1 & MASK63) << 64) + (m1 >> 63);
    let m1_red = if m1_s >= P { m1_s - P } else { m1_s };

    let m2 = a0 * b1;
    let m2_s = ((m2 & MASK63) << 64) + (m2 >> 63);
    let m2_red = if m2_s >= P { m2_s - P } else { m2_s };

    let lo_red = reduce_127(a0 * b0);

    add_mod(add_mod(hi, lo_red), add_mod(m1_red, m2_red))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn field_mul_mod_edge_cases() {
        assert_eq!(mul_mod(0, P - 1), 0);
        assert_eq!(mul_mod(1, P - 1), P - 1);
        assert_eq!(mul_mod(P - 1, P - 1), 1); // (-1)*(-1) = 1 mod P
        // 2^64 * 2^63 = 2^127 = 1 mod P
        assert_eq!(mul_mod(1u128 << 64, 1u128 << 63), 1);
        // 2^64 * 2^64 = 2^128 = 2 mod P
        assert_eq!(mul_mod(1u128 << 64, 1u128 << 64), 2);
        // (P - 2) * (P - 3) = 6 mod P
        assert_eq!(mul_mod(P - 2, P - 3), 6);
        // Large mixed limbs: check distributivity (a + b) * c == a*c + b*c
        let vals = [
            0u128,
            1,
            2,
            (1u128 << 63) - 1,
            1u128 << 63,
            u128::from(u64::MAX),
            1u128 << 64,
            (1u128 << 100) + 123_456_789,
            P - 1,
            P - 42,
        ];
        for &a in &vals {
            for &b in &vals {
                for &c in &vals {
                    assert_eq!(
                        mul_mod(add_mod(a, b), c),
                        add_mod(mul_mod(a, c), mul_mod(b, c)),
                        "distributivity failed for ({a}, {b}, {c})"
                    );
                }
            }
        }
    }

    #[test]
    fn sl2_group_laws_and_non_commutativity() {
        let m1 = Sl2::from_digest(&Digest([1; 32]));
        let m2 = Sl2::from_digest(&Digest([2; 32]));
        let m3 = Sl2::from_digest(&Digest([3; 32]));
        assert!(m1.is_valid());
        assert!(m2.is_valid());
        assert!(m3.is_valid());
        assert!(Sl2::IDENTITY.is_valid());

        // Identity.
        assert_eq!(m1.mul(&Sl2::IDENTITY), m1);
        assert_eq!(Sl2::IDENTITY.mul(&m1), m1);

        // Associativity.
        let lhs = m1.mul(&m2).mul(&m3);
        let rhs = m1.mul(&m2.mul(&m3));
        assert_eq!(lhs, rhs);
        assert!(lhs.is_valid());

        // Order sensitivity (non-commutative).
        assert_ne!(m1.mul(&m2), m2.mul(&m1));

        // Round-trip bytes.
        let bytes = lhs.to_bytes();
        assert_eq!(Sl2::from_bytes(&bytes), Some(lhs));

        // Corrupted determinant rejected.
        let mut bad = bytes;
        bad[0] ^= 1;
        assert_eq!(Sl2::from_bytes(&bad), None);
    }
}
