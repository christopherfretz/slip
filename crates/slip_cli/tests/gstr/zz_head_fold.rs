//! Review probe (WP-385): a head obligation's completeness rule is per
//! observer, but the run's fold (§10.3) passes a member that holds in one
//! observer and is not seen in another. An observer whose expansions of the
//! head are not all answered (here: one only stringised) is incomplete, so
//! alone it leaves the member unseen; beside a second observer where the
//! member holds, the member passes the run (the digest still rejects b).

use super::*;
use slip_verify::spelling::Outcome;

const H: &str = "\
#pragma once
namespace llvm { namespace X86 { enum F { FEATURE_AVX = 3 }; } }
#define F(E) ::llvm::X86::FEATURE_##E
#define STR(x) #x
#define STR2(x) STR(x)
";
/// One plain expansion: holds, complete.
const A: &str = "#include \"h.h\"\nint main() { return F(AVX) == 3 ? 0 : 1; }\n";
/// One plain expansion and one only stringised, read at run time.
const B: &str = "#include \"h.h\"\n\
int g() { return F(AVX); }\n\
const char *s = STR2(F(AVX));\n\
int main() { return g() == 3 && s[2] == 'l' ? 0 : 1; }\n";

fn outcomes(rep: &Report) -> String {
    rep.spellings()
        .iter()
        .map(|o| match o {
            Outcome::Passed { .. } => 'P',
            Outcome::DenotesOther { .. } => 'F',
            Outcome::Unseen => 'U',
        })
        .collect()
}

/// Verifies the observers `mains` over one overlay of `h.h` (every `llvm`
/// respelled `mason`) with one head obligation at `FEATURE_##E`.
fn fold(name: &str, mains: &[&str]) -> (String, RunVerdict, Vec<String>, String) {
    let files = [("h.h", H), ("a.cpp", A), ("b.cpp", B)];
    let fx = Fx::new(&format!("zz-head-fold-{name}"), &files);
    let obs: Vec<Observer> = mains.iter().map(|m| fx.observer(m, &[], 0)).collect();
    let pres: Vec<Digest> = obs.iter().map(|o| fx.map_and_publish(o).1).collect();
    let hi = (H.find("FEATURE_##E").unwrap() + "FEATURE_##E".len()) as u64;
    let key = fx.pre_key(&obs[0], "llvm::X86::FEATURE_AVX");
    let members = vec![HeadMember { ident: b"FEATURE_AVX".to_vec(), key }];
    let edits: Vec<(&str, usize, Vec<TestPiece>)> =
        (0..H.matches("llvm").count()).map(|i| ("llvm", i, lit("mason"))).collect();
    let (overlay, ovly_id) =
        fx.build_overlay_with_heads(&[("h.h", edits)], vec![], &[("h.h", hi, members)]);
    let declared = ns_declared("mason", "llvm", vec![]);
    let mut shards = Vec::new();
    let mut decl_id = Digest([0; 32]);
    for o in &obs {
        let (s, d) = fx.verify_overlay(o, ovly_id, &overlay, declared.clone());
        decl_id = d;
        shards.push(s);
    }
    let kinds: Vec<String> = shards
        .iter()
        .map(|s| format!("{:?} {:?}", s.verdict.as_ref().map(|v| v.kind), s.spellings))
        .collect();
    let list: Vec<(&Observer, &Shard, Digest)> =
        obs.iter().zip(&shards).zip(&pres).map(|((o, s), p)| (o, s, *p)).collect();
    let rep = fx.fold_overlay(ovly_id, &overlay, &declared, decl_id, false, &list);
    (outcomes(&rep), rep.verdict(), kinds, rep.to_text())
}

#[test]
fn zz_head_fold_unseen_expansion_in_one_observer() {
    let a = fold("a", &["a.cpp"]);
    eprintln!("A alone: {} {:?} {:?}", a.0, a.1, a.2);
    let b = fold("b", &["b.cpp"]);
    eprintln!("B alone: {} {:?} {:?}", b.0, b.1, b.2);
    let ab = fold("ab", &["a.cpp", "b.cpp"]);
    eprintln!("A+B: {} {:?} {:?}\n{}", ab.0, ab.1, ab.2, ab.3);
    assert_eq!(a.0, "P", "a alone holds");
    assert_eq!(b.0, "U", "b alone: incomplete, unseen");
    // The head check counts b's unanswered (stringised) expansion as covered
    // by a's answer: the member passes the run, although alone b leaves it
    // unseen. Only the digest (b: StringLiteral changed, mismatch) keeps
    // the run from verifying.
    assert_eq!(ab.0, "P", "a member unseen in b (incomplete) passes on a's answer");
    assert_ne!(ab.1, RunVerdict::Verified, "b's mismatch rejects the run");
}
