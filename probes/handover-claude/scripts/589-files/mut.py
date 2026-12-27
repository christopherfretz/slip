"""Puts the ZZ_MUT switches of WP-589's mutants into a scratch worktree."""
import sys,pathlib
R=pathlib.Path(sys.argv[1])/'crates/slip_refactor/src/relocate'
def sub(p,a,b):
    t=(R/p).read_text(); assert t.count(a)==1,(p,a,t.count(a)); (R/p).write_text(t.replace(a,b))
C='requalify/claims.rs'
sub(C,"pair.is_some() || matches!(row.proposal, Proposal::Keep | Proposal::None)",
"""{ let m = zz(); (pair.is_some() && m != "nopair") || match m.as_str() {
 "p1_none_at_all" => false, "keep_only" => matches!(row.proposal, Proposal::Keep),
 "none_only" => matches!(row.proposal, Proposal::None), "any" => true,
 _ => matches!(row.proposal, Proposal::Keep | Proposal::None) } }""")
sub(C,"                if !builder.admits_replace(*file, *lo, *hi, pieces) {\n",
"""                if zz() == "err" && !builder.stances_at(*file, *lo, *hi).is_empty() {
                    return Err("requalify: a directive retarget meets a claim".to_owned());
                }
                if !builder.admits_replace(*file, *lo, *hi, pieces) {
""")
sub(C,"if let Some((_, off)) = sites.get(d) {\n                        let note = format!(\"{RETARGET_UN","if let Some((_, off)) = sites.get(d).filter(|_| zz() != \"no_note\") {\n                        let note = format!(\"{RETARGET_UN")
sub(C,"*counters.entry(\"m4.rq.udir.unwritable\".to_owned()).or_default() += 1;","if zz() != \"no_counter\" { *counters.entry(\"m4.rq.udir.unwritable\".to_owned()).or_default() += 1; }")
t=(R/C).read_text(); (R/C).write_text(t.replace("fn write_directive_edits(","pub(in crate::relocate) fn zz() -> String { std::env::var(\"ZZ_MUT\").unwrap_or_default() }\nfn write_directive_edits(",1))
sub('blocks.rs',""".filter(|c| c.file == file && c.lo < hi && lo < c.hi)
            .all(|c| (c.lo, c.hi, c.stance) == (lo, hi, Stance::Replace) && c.pieces == pieces)""",
""".filter(|c| { let m = super::requalify::zz589(); (c.file == file || m == "file") && match m.as_str() {
 "equal" => (c.lo, c.hi) == (lo, hi), "le_lo" => c.lo <= hi && lo < c.hi, "le_hi" => c.lo < hi && lo <= c.hi,
 "always" => false, _ => c.lo < hi && lo < c.hi } })
 .all(|c| { let m = super::requalify::zz589(); (c.lo, c.hi) == (lo, hi) && (c.stance == Stance::Replace || m == "stance") && (c.pieces == pieces || m == "pieces") })""")
sub('requalify/mod.rs',"pub use claims::{write_claims, write_claims_declining};","pub use claims::{write_claims, write_claims_declining};\npub(in crate::relocate) use claims::zz as zz589;")
# where a retargeted directive's row has another proposal than Keep
sub(C,"{ let m = zz(); (pair.is_some()","""{ let m = zz(); if let Some(p) = std::env::var_os("ZZ_LOG") { use std::io::Write; let _ = std::fs::OpenOptions::new().append(true).create(true).open(p).unwrap().write_all(format!("ROW pair={} {:?} {}\\n", pair.is_some(), row.proposal, std::env::args().next().unwrap()).as_bytes()); } (pair.is_some()""")
