p='crates/slip_refactor/src/relocate/requalify/claims.rs'
s=open(p).read()
old="""                .is_some_and(|applied| {
                    matches!(applied.edit, udir::UdirEdit::Retarget { pair: Some(_), .. })
                })
            {
                // A retarget owns its entire nomination in this observer.
                continue;
            }
"""
new="""                .is_some_and(|applied| match &applied.edit {
                    udir::UdirEdit::Retarget { pair, .. } => {
                        pair.is_some() || matches!(row.proposal, Proposal::Keep | Proposal::None)
                    }
                    _ => false,
                })
            {
                // A retarget owns its entire nomination in this observer. WP-589:
                // a `Keep` or `None` here is no evidence against it. Both only say
                // that P0 has no edit of its own for a target found through another
                // directive (a target found lexically is `Prefix`, no claim), and
                // both read the target before U1's edit. A row that proposes an edit
                // or a refusal still makes its claim, which the retarget then meets
                // in [`write_directive_edits`].
                continue;
            }
"""
assert s.count(old)==1; s=s.replace(old,new)
old="""                if !builder.stances_at(*file, *lo, *hi).is_empty() {
                    return Err(format!(
                        "requalify: a directive retarget at {file:?}+{lo}..{hi} meets a claim \\
                         of the plan (fail closed)"
                    ));
                }
"""
new="""                if !builder.admits_replace(*file, *lo, *hi, pieces) {
                    if let Some((_, off)) = sites.get(d) {
                        let note = format!("{RETARGET_UNAVAILABLE_NOTE}{off}").into_bytes();
                        builder.push_note(*file, *lo, *hi, note);
                    }
                    *counters.entry("m4.rq.udir.unwritable".to_owned()).or_default() += 1;
                    continue;
                }
"""
assert s.count(old)==1; s=s.replace(old,new)
old="""directive's `;`, bound to it, rank 2 (design 09 §7). A `retarget` whose range the
/// plan already claims fails closed. A pair"""
assert s.count(old)==1
s=s.replace(old,"""directive's `;`, bound to it, rank 2 (design 09 §7). A `retarget` that overlaps a
/// claim of the plan is written only when each such claim is the same edit (same
/// range, same pieces): the two are then one claim with both derivations
/// (`spec/edits.md` §4.3). Otherwise the claim stands and the retarget is not
/// written: it is noted at the target ([`RETARGET_UNAVAILABLE_NOTE`]) and counted in
/// `m4.rq.udir.unwritable`, and verify judges the image without it (WP-589). A pair""")
old="""/// The prefix of [`fallback_note`]'s message."""
assert s.count(old)==1
s=s.replace(old,"""/// The prefix of the note at a directive's target whose retarget meets another claim
/// of the plan and is not written (WP-589). The directive's file offset follows.
const RETARGET_UNAVAILABLE_NOTE: &str = "directive_retarget_unavailable: ";

"""+old)
open(p,'w').write(s)
p='crates/slip_refactor/src/relocate/blocks.rs'
s=open(p).read()
old="""    /// The sites `(file, lo, hi)` of every `replace` claim recorded so far, in the
"""
assert s.count(old)==1
s=s.replace(old,"""    /// Whether a replacement of `[lo, hi)` by `pieces` agrees with the plan's claims:
    /// each recorded claim that overlaps the range is that same replacement (WP-589).
    pub(super) fn admits_replace(&self, file: FileId, lo: u64, hi: u64, pieces: &[Piece]) -> bool {
        self.claims.iter().filter(|c| c.file == file && c.lo < hi && lo < c.hi).all(|c| {
            (c.lo, c.hi, c.stance) == (lo, hi, Stance::Replace) && c.pieces == pieces
        })
    }

"""+old)
open(p,'w').write(s)
