//! Read both kinds of repair evidence on the first map. A later replan
//! can keep the target in place and lose the original refusal.
use super::*;
use crate::case_scratch::Scratch;
use crate::relocate::blocks::{
    MigratePlan, finish_unit_plan, plan_blocks, unit_plan_input, write_requalify_claims,
};
use crate::relocate::requalify::{JudgeAction, JudgeCertificate, PostReason};
use crate::relocate::{extract_facts, publish_facts};
use slip_kiln::ParseOptions;
use slip_kiln::snippet::{Extra, Snippet, parse_with_tables};
use slip_kiln::tree::Tree;
use slip_reduce::Shards;
use slip_reduce::fold::{Derived, FoldOptions, NoFiles, Wraps, fold};

struct One(Digest, Vec<u8>);
impl Shards for One {
    fn open(&self, i: usize) -> Result<Option<Vec<u8>>, String> {
        assert_eq!(i, 0);
        Ok(Some(self.1.clone()))
    }
    fn len(&self) -> usize {
        1
    }
    fn observer(&self, i: usize) -> Digest {
        assert_eq!(i, 0);
        self.0
    }
}

fn plan(src: &str, body: &str, ladders: bool) -> MigratePlan {
    let scratch = Scratch::in_test_root_or_temp("wp514-claims").unwrap();
    let tree = Tree::new(
        &scratch,
        "case",
        &[
            ("m.cpp", src.as_bytes()),
            ("gen.inc", body.as_bytes()),
            ("decl.h", b"namespace legacy { struct A {}; }\n"),
            ("again.h", b"namespace legacy { struct A; }\n"),
            ("nested.h", b"#include \"gen.inc\"\n"),
            (
                "dep/lookup.h",
                b"namespace legacy { inline int fixed(){return 1;} }\nusing namespace legacy;\n",
            ),
        ],
    )
    .unwrap();
    let own = Ownership {
        owned: vec![tree.root().as_os_str().as_encoded_bytes().to_vec()],
        readonly: vec![tree.root().join("dep").as_os_str().as_encoded_bytes().to_vec()],
        rebuilt: vec![tree.root().join("gen.inc").as_os_str().as_encoded_bytes().to_vec()],
    };
    let rule = MigrateRule::parse("legacy", "acme").unwrap();
    let obs = tree.observer("m.cpp", "c++20", &[]);
    let mut opts = ParseOptions::default();
    opts.written = true;
    opts.pp_record = true;
    let (mut shard, facts) = tree
        .parse(&obs, &opts, |unit| {
            let path = |f| unit.real_path(f).unwrap_or_default().to_vec();
            extract_facts(unit, &rule, &own, &path).unwrap()
        })
        .unwrap();
    let mut blobs = BTreeMap::new();
    shard.facts = Some(publish_facts(&facts.unwrap(), &mut blobs).unwrap());
    let mut settings = FoldOptions::new(rule.clone(), own.clone(), Wraps::Wired, Derived::Unwired);
    let folded = fold(&One(obs.id, shard.to_bytes()), &blobs, &NoFiles, &mut settings).unwrap();
    let (_, plan) = tree
        .parse(&obs, &opts, |unit| {
            let path = |f| unit.real_path(f).unwrap_or_default().to_vec();
            let sites = Sites::new(unit, &own);
            let files = |f| sites.file_ref(f);
            let input = unit_plan_input(unit, &path);
            let mut keys = Keys::new(&input);
            let mut basis = BasisLookup::new(&folded.basis, &folded.parts_bytes);
            let mut builder = MigrateClaimBuilder::new();
            builder.site_ladders = ladders;
            plan_blocks(unit, &rule, &own, &mut keys, &mut basis, &files, &path, &mut builder)
                .unwrap();
            builder.enable_judge_sites();
            write_requalify_claims(
                unit,
                &rule,
                &own,
                &mut keys,
                &mut basis,
                &files,
                &path,
                &mut builder,
            )
            .unwrap();
            finish_unit_plan(builder, obs.id, basis)
        })
        .unwrap();
    plan.unwrap()
}

fn claim<'a>(plan: &'a MigratePlan, path: &str, lo: u64) -> &'a slip_model::edits::Claim {
    plan.edits
        .claims
        .iter()
        .find(|c| plan.edits.files[c.file as usize].path.ends_with(path.as_bytes()) && c.lo == lo)
        .unwrap()
}

#[test]
fn wp535_refusals_and_editable_replacements_record_alias_evidence() {
    let src = "namespace legacy { int v; int k=v; }\nint value=legacy::v;\n#include \"gen.inc\"\n";
    let body = "int q = legacy::v;";
    for ladders in [true, false] {
        let result = plan(src, body, ladders);
        let keep = src.find("v; }").unwrap() as u64;
        let write = src.find("legacy::v").unwrap() as u64;
        let refused = body.find("legacy").unwrap() as u64;
        assert_eq!(claim(&result, "m.cpp", keep).stance, EditStance::Keep);
        assert_eq!(claim(&result, "m.cpp", write).stance, EditStance::Replace);
        let c = claim(&result, "gen.inc", refused);
        assert_eq!((c.stance, c.reason), (EditStance::Refuse, Reason::Rebuilt));
        if !ladders {
            assert!(result.old_names.is_empty());
            continue;
        }
        let [name, editable] = result.old_names.iter().collect::<Vec<_>>()[..] else {
            panic!("{:?}", result.old_names)
        };
        assert!(name.path.ends_with(b"/gen.inc"));
        assert_eq!((name.lo, name.hi), (refused, refused + 6));
        let v = body.rfind('v').unwrap() as u64;
        assert_eq!(name.components, [(v, v + 1)]);
        let site = result.judge_sites.iter().find(|s| u64::from(s.lo) == write).unwrap();
        let key = site.candidates[0].expected.key;
        assert!(editable.path.ends_with(b"/m.cpp"));
        assert_eq!(editable.lo, write);
        assert_eq!(editable.target, Ok((key, key)));
        assert_eq!(name.target, Ok((key, key)));
        assert!(name.enumerator.is_none());
    }
}

#[test]
fn wp514_rebuilt_evidence_uses_the_selected_overload_and_the_enumerator_owner() {
    let src = r#"namespace legacy {
    int fn(int){return 1;}
    int fn(double){return 2;}
    enum E { choice };
}
int a=legacy::fn(1.);
#include "gen.inc"
"#;
    let body = "int q = legacy::fn(1.); int e = legacy::choice;";
    let result = plan(src, body, true);
    let [call, choice, editable] = result.old_names.iter().collect::<Vec<_>>()[..] else {
        panic!("{:?}", result.old_names)
    };
    let key = result
        .judge_sites
        .iter()
        .find(|s| s.lo as usize == src.find("legacy::fn").unwrap())
        .unwrap()
        .candidates[0]
        .expected
        .key;
    assert_eq!(editable.target, Ok((key, key)));
    assert_eq!(call.target, Ok((key, key)));
    let (entity, owner) = choice.target.unwrap();
    assert_ne!(entity, owner);
    assert!(choice.enumerator.is_some());
}

fn reading(left: &str, right: &str, ladders: bool) -> Option<Digest> {
    let src = format!(
        "namespace legacy {{ int fn(int); int fn(double); }}\n\
         using namespace legacy;\n\
         #define BOTH(x) (x({left}) + x({right}))\n\
         template<class T> int test(T t){{return BOTH(fn);}}\n"
    );
    let plan = plan(&src, "", ladders);
    let lo = src.rfind("fn").unwrap() as u64;
    let c = claim(&plan, "m.cpp", lo);
    assert_eq!((c.tiers, c.votes, c.hi), (tiers::T1, 2, lo + 2));
    assert_eq!(c.stance, EditStance::Keep);
    let site = plan.judge_sites.iter().find(|s| u64::from(s.lo) == lo)?;
    assert_eq!(u64::from(site.hi), lo + 2);
    let [candidate] = &site.candidates[..] else { panic!("{site:?}") };
    assert_eq!(candidate.action, JudgeAction::Keep);
    assert_eq!(candidate.check, JudgeCertificate::Post(PostReason::UncertifiedKeep));
    Some(candidate.expected.key)
}

#[test]
fn wp514_disagreeing_deliveries_have_no_keep_reading() {
    let i = reading("1", "1", true).unwrap();
    let d = reading("1.", "1.", true).unwrap();
    assert_ne!(i, d);
    assert_eq!(reading("1", "1.", true), None);
    assert_eq!(reading("1.", "1", true), None);
    assert_eq!(reading("1", "1", false), None);
}

#[test]
fn wp514_one_dependent_delivery_leaves_the_argument_without_a_keep_reading() {
    // The first call selects fn(int). The call on T has no exact macro
    // argument binding until instantiation, even when both spellings match.
    assert!(reading("1", "1", true).is_some());
    assert_eq!(reading("1", "t", true), None);
    assert_eq!(reading("t", "1", true), None);
}

#[test]
fn wp514_file_local_target_has_no_shared_alias_key() {
    let src = "namespace legacy { static int v; }\n#include \"gen.inc\"\n";
    let result = plan(src, "int q = legacy::v;", true);
    let [name] = result.old_names.iter().collect::<Vec<_>>()[..] else {
        panic!("{:?}", result.old_names)
    };
    assert_eq!(name.target, Err("not_nameable"));
}

#[test]
fn wp514_unrecorded_delivery_cannot_supply_a_keep_reading() {
    // Only the first copy has a name-use row. The second names a local
    // variable, so it cannot share the binding of the call.
    for (tail, expected) in [("int x;", false), ("", true)] {
        let src = format!(
            "namespace legacy {{int fn(int);}}\n\
             #define BOTH(x) x(1); {tail}\n\
             namespace legacy {{ void test(){{ BOTH(fn) }} }}\n"
        );
        let result = plan(&src, "", true);
        let lo = src.rfind("fn").unwrap() as u64;
        let c = claim(&result, "m.cpp", lo);
        assert_eq!((c.votes, c.tiers), (1, tiers::T1));
        let site = result.judge_sites.iter().find(|s| u64::from(s.lo) == lo);
        if expected {
            assert_eq!(c.stance, EditStance::Replace);
            assert_eq!(site.unwrap().candidates[0].action, JudgeAction::Keep);
        } else {
            assert_eq!(c.stance, EditStance::Refuse);
            assert!(c.notes.iter().any(|n| n == b"cause use_unrecorded"));
            assert_eq!(site, None);
        }
    }
}

#[test]
fn wp514_keep_reading_does_not_overwrite_an_argument_write() {
    // The position builtin defeats the nominal lookup. WP-513 can still
    // offer an actual rooted write for the judge to check on the image.
    let src = r#"#include "dep/lookup.h"
#define CAT0(a,b) a##b
#define CAT(a,b) CAT0(a,b)
namespace legacy { inline int fn(int x){return x;} }
void fail(const char *);
int CAT(marker_,__LINE__);
#define CHECK(x) ((x(1))==1?(void)0:fail(true ? #x : "error"))
void test(){ CHECK(fn); }
"#;
    let result = plan(src, "", true);
    let lo = src.rfind("fn").unwrap() as u64;
    let c = claim(&result, "m.cpp", lo);
    assert_eq!((c.stance, c.reason), (EditStance::Refuse, Reason::SpellRejected));
    let site = result.judge_sites.iter().find(|s| u64::from(s.lo) == lo).unwrap();
    let [candidate] = &site.candidates[..] else { panic!("{site:?}") };
    assert_eq!(candidate.action, JudgeAction::Replace(b"::acme::fn".to_vec()));
}

#[test]
fn wp514_mixed_components_leave_a_gap_in_the_delivery_record() {
    for (name, arg, delivered) in [("x", "legacy::v", true), ("legacy::x", "v", false)] {
        let text =
            format!("namespace legacy {{int v;}}\n#define USE(x) {name}\nint q=USE({arg});\n");
        let snippet =
            Snippet { files: &[("m.cpp", &text)], main: "m.cpp", include: &[], std: "c++20" };
        parse_with_tables(&snippet, &Extra::default(), |p| {
            assert_eq!(p.errors, 0, "{}", p.diagnostics);
            let (id, _) = p.ast.written_refs.iter().find(|(_, r)| r.role == RefRole::Expr).unwrap();
            let fates = site_fates(p.unit(), p.ast, &[id]);
            assert_eq!(fates.delivered, delivered, "{fates:?}");
            assert_eq!(fates.guard.map(|g| g.cause), (!delivered).then_some("record_gap"));
        })
        .unwrap();
    }
}

#[test]
fn wp514_alias_components_do_not_cross_the_generated_file_boundary() {
    // The qualifier is in the generated file and the terminal token
    // comes from the including file at a numerically later offset.
    let src = "namespace legacy { int v; }\n#include \"gen.inc\"\nv;\n";
    let result = plan(src, "int q=legacy::\n", true);
    let [name] = result.old_names.iter().collect::<Vec<_>>()[..] else {
        panic!("{:?}", result.old_names)
    };
    assert!(name.path.ends_with(b"/gen.inc"));
    assert_eq!((name.lo, name.hi), (6, 12));
    assert!(name.target.is_ok());
    assert!(name.components.is_empty());
}

#[test]
fn wp514_missing_file_key_cannot_name_a_local_target() {
    // Snippets have no real file path. A static declaration has an entity
    // key but its translation-unit key requires a physical file.
    let text = "namespace legacy {static int v;} int n=legacy::v;";
    let snippet = Snippet { files: &[("m.cpp", text)], main: "m.cpp", include: &[], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let (id, row) = p.ast.written_refs.iter().find(|(_, r)| r.role == RefRole::Expr).unwrap();
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let path = |f| p.unit().real_path(f).unwrap_or_default().to_vec();
        let input = unit_plan_input(p.unit(), &path);
        let mut keys = Keys::new(&input);
        let decl = row.entity.unwrap();
        assert!(keys.key_id(decl).is_ok());
        assert!(keys.unit_id(decl).is_err());
        let lo = text.find("legacy::v").unwrap() as u64;
        let at = At { file: p.main_file, lo, hi: lo + 6, tier: tiers::T0, macro_site: None };
        let stance = Stance::Refuse { reason: Reason::Rebuilt.into(), pins: Pins::default() };
        let mut builder = MigrateClaimBuilder::new();
        let own = Ownership { owned: vec![b"/".to_vec()], readonly: vec![], rebuilt: vec![] };
        let world = World::build(p.unit(), &rule, &own, &builder).unwrap();
        let mut reader = AliasReader::new(p.unit(), &rule, &own, &path);
        record_old_name(
            &mut reader,
            &world,
            &mut keys,
            &mut NsCache::new(&rule),
            (&Claim::one(id, at, stance, true), id),
            &[],
            &mut builder,
        );
        let [name] = builder.old_names.iter().collect::<Vec<_>>()[..] else {
            panic!("{:?}", builder.old_names)
        };
        assert_eq!(name.target, Err("not_nameable"));
    })
    .unwrap();
}

#[test]
fn wp535_definition_and_friend_cannot_request_an_import() {
    // Rebuilt definitions normally force the existing opening stay.
    // Exercise their written roles independently of that earlier stay.
    let text = "namespace legacy { int f(); }\n\
                int legacy::f(){ return 1; }\n\
                struct S { friend int legacy::f(); };";
    check_declarators(text, &["declarator_id", "friend_declaration"]);
}

#[test]
fn wp535_qualified_declarators_through_a_directive_never_request_an_import() {
    // A definition, redeclaration or explicit specialization cannot
    // name a function imported into the old namespace. The qualifier
    // can itself be reached through an unchanged using-directive.
    for (primary, decl, cause) in [
        ("int f(int);", "int sub::f(int n) { return n; }", "declarator_id"),
        ("int f(int);", "int sub::f(int);", "declarator_id"),
        (
            "template<class T> int f(T);",
            "template<> int sub::f<int>(int n){return n;}",
            "specialization_target",
        ),
    ] {
        for (route, prefix) in [("using namespace legacy;", ""), ("", "legacy::")] {
            let name = decl.replace("sub::", &format!("{prefix}sub::"));
            let text =
                format!("namespace legacy {{ namespace sub {{ {primary} }} }}\n{route}\n{name}");
            check_declarators(&text, &[cause]);
        }
    }
}

fn check_declarators(text: &str, causes: &[&str]) {
    let snippet = Snippet { files: &[("m.cpp", text)], main: "m.cpp", include: &[], std: "c++20" };
    parse_with_tables(&snippet, &Extra::default(), |p| {
        assert_eq!(p.errors, 0, "{}", p.diagnostics);
        let rule = MigrateRule::parse("legacy", "acme").unwrap();
        let path = |f| p.unit().real_path(f).unwrap_or_default().to_vec();
        let input = unit_plan_input(p.unit(), &path);
        let mut keys = Keys::new(&input);
        let mut builder = MigrateClaimBuilder::new();
        let own = Ownership { owned: vec![b"/".to_vec()], readonly: vec![], rebuilt: vec![] };
        let world = World::build(p.unit(), &rule, &own, &builder).unwrap();
        let mut reader = AliasReader::new(p.unit(), &rule, &own, &path);
        for (id, row) in p.ast.written_refs.iter() {
            let QualLink::Entry(qualifier) = row.qualifier.link() else { continue };
            if row.role == RefRole::Nns {
                continue;
            }
            let leader = p.ast.written_refs.get(qualifier);
            let (file, lo, hi) = p.sm.editable_file_range(leader.range).unwrap();
            let at = At {
                file,
                lo: u64::from(lo),
                hi: u64::from(hi),
                tier: tiers::T0,
                macro_site: None,
            };
            let stance = Stance::Refuse { reason: Reason::Rebuilt.into(), pins: Pins::default() };
            record_old_name(
                &mut reader,
                &world,
                &mut keys,
                &mut NsCache::new(&rule),
                (&Claim::one(id, at, stance, true), id),
                &[],
                &mut builder,
            );
        }
        assert_eq!(
            builder.old_names.iter().map(|r| r.target).collect::<Vec<_>>(),
            causes.iter().map(|&cause| Err(cause)).collect::<Vec<_>>(),
            "{text}"
        );
    })
    .unwrap();
}

#[test]
fn wp556_generated_class_uses_witness_the_direct_include_and_only_earlier_closes() {
    let src = "#include \"decl.h\"\n#include \"gen.inc\"\n#include \"again.h\"\n";
    let body = "struct Row { legacy::A a; }; Row r{legacy::A{}};";
    let result = plan(src, body, true);
    let hash = src.find("#include \"gen.inc\"").unwrap() as u64;
    for (lo, _) in body.match_indices("legacy") {
        let row = result.old_names.iter().find(|r| r.lo == lo as u64).unwrap();
        assert!(row.path.ends_with(b"/gen.inc"));
        let cut = row.local_cut.as_ref().unwrap();
        assert!(cut.path.ends_with(b"/m.cpp"));
        assert_eq!((cut.lo, cut.hi), (hash, hash + 1));
        let [close] = row.visible_closes.as_slice() else { panic!("{row:?}") };
        assert!(close.path.ends_with(b"/decl.h"));
        assert_eq!((close.lo, close.hi), (32, 33));
    }
}

#[test]
fn wp556_nested_include_and_target_introduced_inside_include_have_no_local_cut() {
    for (src, body) in [
        ("#include \"decl.h\"\n#include \"nested.h\"\n", "legacy::A a;"),
        ("#include \"gen.inc\"\n", "#include \"decl.h\"\nlegacy::A a;"),
    ] {
        let result = plan(src, body, true);
        let [row] = result.old_names.iter().collect::<Vec<_>>()[..] else {
            panic!("{:?}", result.old_names);
        };
        assert!(row.target.is_ok());
        assert_eq!(row.local_cut, None, "{src}");
        let [close] = row.visible_closes.as_slice() else { panic!("{row:?}") };
        assert!(close.path.ends_with(b"/decl.h"));
    }
}

#[test]
fn wp556_argument_uses_a_cut_before_the_enclosing_member_but_plain_use_does_not() {
    let src = "#include \"decl.h\"\n#define SHOW(x) ((void)(x), (void)#x)\n\
               void test() { SHOW(legacy::A{}); }\nlegacy::A a;\n";
    let result = plan(src, "", true);
    let [argument, plain] = result.old_names.iter().collect::<Vec<_>>()[..] else {
        panic!("{:?}", result.old_names);
    };
    let lo = src.find("void test").unwrap() as u64;
    let cut = argument.local_cut.as_ref().unwrap();
    assert!(cut.path.ends_with(b"/m.cpp"));
    assert_eq!((cut.lo, cut.hi), (lo, lo + 4));
    assert_eq!(plain.local_cut, None);
    assert_eq!(plain.visible_closes, argument.visible_closes);
    assert_eq!(plain.visible_closes.len(), 1);
}

#[test]
fn wp556_nested_enum_uses_the_close_of_its_outer_opening() {
    let src = "namespace legacy { namespace sub { enum E { choice }; } }\n#include \"gen.inc\"\n";
    let result = plan(src, "int n = legacy::sub::choice;", true);
    let [row] = result.old_names.iter().collect::<Vec<_>>()[..] else {
        panic!("{:?}", result.old_names);
    };
    let (entity, owner) = row.target.unwrap();
    assert_ne!(entity, owner);
    let [close] = row.visible_closes.as_slice() else { panic!("{row:?}") };
    let lo = src.rfind('}').unwrap() as u64;
    assert!(close.path.ends_with(b"/m.cpp"));
    assert_eq!((close.lo, close.hi), (lo, lo + 1));
    assert_eq!(row.local_cut, None);
}

#[test]
fn wp556_local_cut_requires_unique_projected_lookup_even_for_a_selected_call() {
    for (other, unique) in [("", true), ("int f(double){return 2;}", false)] {
        let src = format!("namespace legacy {{ int f(int){{return 1;}} {other} }}\n#include \"gen.inc\"\n");
        let result = plan(&src, "int n = legacy::f(1);", true);
        let [row] = result.old_names.iter().collect::<Vec<_>>()[..] else {
            panic!("{:?}", result.old_names);
        };
        assert!(row.target.is_ok());
        assert_eq!(row.visible_closes.len(), 1);
        assert_eq!(row.local_cut.is_some(), unique, "{row:?}");
    }
}

#[test]
fn wp556_no_cut_when_the_header_closes_only_after_the_use_inside_it() {
    let src = "namespace legacy { struct A {};\n#include \"gen.inc\"\n}\n";
    let result = plan(src, "legacy::A a;\n", true);
    let [row] = result.old_names.iter().collect::<Vec<_>>()[..] else {
        panic!("{:?}", result.old_names);
    };
    assert!(row.target.is_ok());
    // The include is inside legacy, not a translation-unit insertion point.
    // Its enclosing opening cannot host the import until after this use.
    assert_eq!(row.local_cut, None);
    assert!(row.visible_closes.is_empty());
}
