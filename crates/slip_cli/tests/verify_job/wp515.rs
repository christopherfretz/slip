//! WP-515. Verify a fully advertised import independently of what a repair
//! can offer. Look up the three exempted keys in a separate strict run.
use super::*;
use slip_model::{
    hash::content_digest,
    migrate::MigrateRule,
    overlay::{Content, Overlay, OverlayFile, OverlaySpan},
};

fn twin(tag: &str, body: &str) -> Shard {
    let before = "namespace legacy { constexpr int choose(long){return 1;} }\n";
    let moved = "namespace acme { constexpr int choose(long){return 1;} }\n";
    let after = format!("{moved}namespace legacy {{ using ::acme::choose; }}\n");
    let source =
        format!("#include \"resident.h\"\n#include \"def.h\"\nusing namespace legacy;\n{body}\n");
    let t = Tree::new(
        tag,
        &[
            ("a.cpp", &source),
            ("resident.h", "namespace acme {constexpr int choose(int){return 2;}}\n"),
            ("def.h", before),
        ],
    );
    let observer = t.observer();
    let map = t.map(&observer);
    assert_eq!(map.outcome.status, Status::Ok);
    t.store.publish_blob(after.as_bytes()).unwrap();
    let content = |s: &str| Content { size: s.len() as u64, content: content_digest(s.as_bytes()) };
    let overlay = Overlay {
        edits: Digest([1; 32]),
        files: vec![OverlayFile {
            path: bytes(&t.subject.join("def.h")),
            pre: content(before),
            post: content(&after),
            spans: vec![
                OverlaySpan { pre_lo: 10, pre_hi: 16, post_lo: 10, post_hi: 14 },
                OverlaySpan {
                    pre_lo: before.len() as u64,
                    pre_hi: before.len() as u64,
                    post_lo: moved.len() as u64,
                    post_hi: after.len() as u64,
                },
            ],
        }],
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    overlay.validate().unwrap();
    let image = Image::overlay(content_id(&overlay.to_bytes()).unwrap(), overlay.into());
    let verify = |created| {
        let rule = MigrateRule::parse("acme", "legacy").unwrap().to_key_rule();
        let mut params = t.params(
            Declared::new(vec![rule], vec![], created, vec![])
                .unwrap()
                .with_files(Some(t.files(&["resident.h"]))),
        );
        params.image = image.clone();
        t.verify_with(&observer, &params).unwrap()
    };
    let strict = verify(vec![]);
    let mut keys: Vec<_> = strict
        .verdict
        .as_ref()
        .unwrap()
        .findings
        .iter()
        .filter(|f| {
            f.kind == FindingKind::Added
                && (f.name.contains("<using ") || f.name.contains("<shadow "))
        })
        .map(|f| f.key.unwrap())
        .collect();
    keys.sort_unstable();
    assert_eq!(keys.len(), 3, "{:?}", strict.verdict);
    verify(keys)
}

#[test]
fn wp515_unchanged_callee_advertises_one_widened_candidate_set() {
    let s = twin("wp515-good", "int a=choose(1L);");
    let tier = s.by_outcome.as_ref().unwrap_or_else(|| panic!("{:?}", s.verdict));
    let [pair] = tier.nominations.as_slice() else { panic!("{tier:?}") };
    assert!(pair.witnessed_same());
    assert_eq!(pair.sites[0].witnesses, 1);
    let [alias] = pair.sites[0].widened.as_slice() else { panic!("{pair:?}") };
    assert!(s.verdict.as_ref().unwrap().used.contains(alias));
    assert_eq!(s.verdict.unwrap().total, 2);
}

#[test]
fn wp515_changed_callee_and_never_instantiated_widening_name_the_use() {
    for (tag, body, reason) in [
        ("wp515-wrong", "int b=choose(1);", "supplied entity differs"),
        (
            "wp515-dependent",
            "template<class T>int f(T t){return choose(t);}",
            "definition candidates differ",
        ),
    ] {
        let s = twin(tag, body);
        assert!(s.by_outcome.is_none());
        let v = s.verdict.unwrap();
        assert_eq!(
            v.findings
                .iter()
                .filter(|f| f.name.contains("witness ")
                    && f.name.contains("a.cpp@")
                    && f.name.contains(reason))
                .count(),
            2,
            "{v:?}"
        );
    }
}
