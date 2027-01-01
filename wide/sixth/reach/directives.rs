//! Measuring aid, not for the tree: every directive record of the fact blobs named on stdin. wide/fifth/reach/directives.rs
//! with one more column: the list of Kiln's (`E keys;namespaces;unkeyed`, or `U` and why it is not exact).
use slip_model::Digest;
use slip_model::migrate::{
    DirectiveScope, DirectiveWitnessRecord, DirectivesFact, FACT_KIND_DIRECTIVES, FACT_KIND_MEMBERS, FactBlob, MembersFact,
};
use std::collections::BTreeSet;
use std::io::{BufRead, Write};
fn hex(v: &[Digest]) -> String {
    v.iter().map(|d| format!("{d}")).collect::<Vec<_>>().join(",")
}
fn main() {
    let mut members = BTreeSet::new();
    let out = std::io::stdout();
    let mut out = std::io::BufWriter::new(out.lock());
    for path in std::io::stdin().lock().lines() {
        let Ok(bytes) = std::fs::read(path.unwrap()) else { continue };
        let Ok(b) = FactBlob::from_bytes(&bytes) else { continue };
        let file = String::from_utf8_lossy(&b.file).into_owned();
        if let Some(p) = b.row(FACT_KIND_MEMBERS) {
            let m = MembersFact::from_bytes(p).unwrap();
            members.extend(m.outside);
            for o in m.openings {
                members.extend(o.members.iter().map(|m| m.key));
                members.extend(o.unnamed.iter().map(|m| m.key));
            }
        }
        if let Some(p) = b.row(FACT_KIND_DIRECTIVES) {
            for e in DirectivesFact::from_bytes(p).unwrap().entries {
                let ns = e.nominated.iter().map(|x| String::from_utf8_lossy(x).into_owned());
                let list = match &e.witnesses {
                    DirectiveWitnessRecord::Exact { keys, namespaces, unkeyed } => {
                        let ns = namespaces.iter().map(|p| {
                            p.iter().map(|x| String::from_utf8_lossy(x)).collect::<Vec<_>>().join("::")
                        });
                        format!("E {};{};{unkeyed}", hex(keys), ns.collect::<Vec<_>>().join(","))
                    }
                    other => format!("U {other:?}"),
                };
                writeln!(
                    out,
                    "D\t{file}\t{}\t{}\t{}\t{}{}{}{}\t{}\t{}\t{}\t{}\t{list}",
                    e.file_offset,
                    ns.collect::<Vec<_>>().join("::"),
                    matches!(e.scope, DirectiveScope::Block { .. }),
                    u8::from(e.reached_unkeyed),
                    u8::from(e.before_unkeyed),
                    u8::from(e.before_nested_unkeyed),
                    u8::from(e.after_unkeyed),
                    hex(&e.reached),
                    hex(&e.before_sample),
                    hex(&e.before_nested_sample),
                    hex(&e.after_sample)
                )
                .unwrap();
            }
        }
    }
    for k in members {
        writeln!(out, "M\t{k}").unwrap();
    }
}
