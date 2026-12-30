//! WP-501. The same-side tie is real, but only a friend declaration in
//! class text can excuse a missing outside declarator in the span audit.
use super::*;
use slip_kiln::{ParseOptions, tree::Tree};
use slip_model::hash::content_digest;
use slip_model::keys::RuleTable;
use slip_model::migrate::{FACT_KIND_MEMBERS, MembersFact, MigrateRule};
use slip_model::overlay::{Content, OverlayFile, OverlaySpan};
use slip_model::transform::Ownership;
use slip_reduce::fold::DeclarationRoot;
use slip_refactor::relocate::{digest_options, extract_with_declarations};

const SOURCE: &str =
    "namespace legacy { void w(); int t(); }\nvoid legacy::w() { int t(); (void)t(); }\n";

fn observations() -> (Vec<u8>, MembersFact, Vec<u8>) {
    let scratch =
        crate::case_scratch::Scratch::in_test_root_or_temp("wp501-block-outside").unwrap();
    let tree = Tree::new(&scratch, "case", &[("m.cpp", SOURCE.as_bytes())]).unwrap();
    let observer = tree.observer("m.cpp", "c++20", &[]);
    let ownership = Ownership {
        owned: vec![observer.command.directory.clone()],
        readonly: vec![],
        rebuilt: vec![],
    };
    let mut options = ParseOptions::default();
    options.pp_record = true;
    options.written = true;
    options.odr_uses = true;
    let (_, parsed) = tree
        .parse(&observer, &options, |unit| {
            assert_eq!(unit.errors(), 0);
            let path = |f| unit.real_path(f).unwrap_or_default().to_vec();
            let input = slip_digest::Input {
                ast: unit.ast(),
                sm: unit.sm(),
                subject_path: &path,
                inclusions: unit.inclusions(),
            };
            let rule = MigrateRule::parse("legacy", "acme").unwrap();
            let rules = RuleTable::new(vec![rule.to_key_rule()]).unwrap();
            let ro = slip_digest::ReadOnlyFiles::new(Some(&ownership), input.sm, &path);
            let output = slip_digest::digest(&input, &digest_options(&rules, &ro));
            let mut written = Vec::new();
            let facts = extract_with_declarations(
                unit,
                &output,
                &rule,
                &ownership,
                &path,
                Some(&mut written),
                false,
            )
            .unwrap();
            let blob =
                facts.blobs.values().find(|(blob, _)| blob.file == observer.main.path).unwrap();
            let members = MembersFact::from_bytes(blob.0.row(FACT_KIND_MEMBERS).unwrap()).unwrap();
            (members, written)
        })
        .unwrap();
    let (members, written) = parsed.unwrap();
    (observer.main.path, members, written)
}

#[test]
fn wp501_outside_block_scope_tie_cannot_excuse_a_missing_write() {
    let (path, members, written) = observations();
    let [opening] = members.openings.as_slice() else { panic!("{members:?}") };
    let units: BTreeSet<_> = opening.members.iter().map(|m| m.key).collect();
    assert_eq!(units.len(), 2);
    // WB4 propagates w's outside status to t in this very file.
    assert_eq!(members.outside, units.iter().copied().collect::<Vec<_>>());
    let at = SOURCE.find("int t();").unwrap() as u64;
    let target = opening.members.iter().find(|m| m.lo == at).unwrap().key;
    let writer = *units.iter().find(|&&k| k != target).unwrap();
    let mut table = Physical::default();
    table.add_written(&written).unwrap();
    let root = opening.name.unwrap();
    table.roots.insert(
        path.clone(),
        vec![DeclarationRoot {
            open: opening.open_offset,
            end: opening.close_offset,
            sites: Spans::from([root]),
            units: units.clone(),
        }],
    );
    table.outside.insert(path.clone(), members.outside.into_iter().collect());
    let lo = SOURCE.find("legacy::w").unwrap() as u64;
    let name = (lo, lo + 9);
    let mut declarations = Declarators::default();
    declarations.direct.insert(path.clone(), BTreeMap::from([(writer, Spans::from([name]))]));
    let content = |s: &str| Content { content: content_digest(s.as_bytes()), size: s.len() as u64 };
    let image = Overlay {
        edits: Digest([0; 32]),
        files: vec![OverlayFile {
            path: path.clone(),
            pre: content(SOURCE),
            post: content(&SOURCE.replace("legacy", "acme")),
            spans: vec![
                OverlaySpan {
                    pre_lo: root.0,
                    pre_hi: root.1,
                    post_lo: root.0,
                    post_hi: root.1 - 2,
                },
                OverlaySpan {
                    pre_lo: name.0,
                    pre_hi: name.1,
                    post_lo: name.0 - 2,
                    post_hi: name.1 - 4,
                },
            ],
        }],
        spellings: vec![],
        heads: vec![],
        spelling_roles: vec![],
        residue: vec![],
    };
    // Only the audit input is varied. The first reading lacks any
    // declarator evidence for t outside the opening. The twin supplies
    // a keep reading for the same target on the same image.
    let applied =
        |d: &Declarators| Census::measure(&table, d, &Ladders::default(), Some(&image)).applied;
    assert_eq!(applied(&declarations), BTreeSet::from([writer]));
    declarations.carried.insert(path, BTreeSet::from([target]));
    assert_eq!(applied(&declarations), units);
}
