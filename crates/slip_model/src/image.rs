//! The image store object, kind `IMAG` (`spec/edits.md` §8, M4; WP-464).
//!
//! Plain data. The binary and JSON forms and invariants are in `formats`.
//!
//! An image is always represented by **one** overlay over the original files
//! (`T(0)`). Its `base` field records history only: parsing an image never
//! chains overlays.

use crate::Digest;
use crate::overlay::ResidueSite;

/// One pass's image in a multi-pass run (`spec/edits.md` §8, M4).
///
/// `IMG := plan, pass, flat: <EDTS id>, overlay: <OVLY id>, base: opt<IMG id>,
/// declared: <DECL id>, residue: list`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ImageObject {
    /// Content id of the plan (`PLAN`).
    pub plan: Digest,
    /// 1-based pass number (`pass >= 1`).
    pub pass: u64,
    /// Content id of the flat edit set (`EDTS`) against `T(0)`.
    pub flat: Digest,
    /// Content id of the single overlay (`OVLY`) over `T(0)`.
    pub overlay: Digest,
    /// History only: content id of the preceding pass's `IMAG` (`None` for
    /// pass 1, `Some` for `pass > 1`). Never consulted when parsing this image.
    pub base: Option<Digest>,
    /// Content id of the declared changes (`DECL`) for this image.
    pub declared: Digest,
    /// Accepted residue sites of this image, strictly ascending by
    /// `(path, lo, hi)`.
    pub residue: Vec<ResidueSite>,
}
