//! A macro body can have two subjects. Resetting the body for a wrap
//! does not mean the other subject's declaration stayed behind.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;
use slip_model::Shard;

#[test]
fn wp465_selected_declaration_releases_the_reset_use_before_comparison() {
    let root = test_root("wp465-selected-declaration");
    let source = "namespace acme { using S=int; }
namespace legacy { struct S {}; struct T {}; }
#define TYPE(T) legacy::T
int main(){return sizeof(TYPE(S))+sizeof(TYPE(T));}
";
    let path = root.join("published.decl");
    let result = run_with_options(
        &root,
        "4",
        source,
        "",
        &[],
        &["--site-ladders", "--declared", path.to_str().unwrap()],
    );
    let id = |v: &Value, field| Digest::from_hex(get_str(v, field).unwrap()).unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let plan = id(&result, "plan");
    let reader = id(unit(&result, "m.cpp"), "observer");
    let ladder = rounds_of(&result)[0].get("site_ladders").unwrap();
    let rows = |name| ladder.get(name).unwrap().as_array().unwrap();
    let [wrap] = rows("repairs") else { panic!("{ladder:?}") };
    assert_eq!(get_str(wrap, "kind"), Some("wrap"));
    let [key] = wrap.get("keys").unwrap().as_array().unwrap() else { panic!("{wrap:?}") };
    let wrapped = Digest::from_hex(key.as_str().unwrap()).unwrap();
    let [first, second, withdrawal] = rows("blame") else { panic!("{ladder:?}") };
    let image = |pass: &Value| {
        let round = get_u64(pass, "verify_round").unwrap();
        let raw = store.read_shard(&plan, Phase::Verify, round, &reader).unwrap().unwrap();
        let binding = Shard::from_bytes(&raw).unwrap().binding.unwrap();
        let overlay = id(pass, "overlay");
        assert_eq!(binding.overlay, Some(overlay));
        let bytes = store.read_object(Object::Overlay, &overlay).unwrap().unwrap();
        let overlay = Overlay::from_bytes(&bytes).unwrap();
        let file = overlay.files.iter().find(|f| f.path.ends_with(b"/m.cpp")).unwrap();
        let post =
            String::from_utf8(store.read_blob(&file.post.content).unwrap().unwrap()).unwrap();
        let bytes = store.read_declared(&binding.declared).unwrap().unwrap();
        (post, Declared::from_bytes(&bytes).unwrap())
    };
    let (moved, before) = image(first);
    assert!(moved.contains("namespace acme { struct S {}; struct T {}; }"));
    assert!(moved.contains("#define TYPE(T) ::acme::T"));
    assert!(before.kept().is_empty());
    // S conflicts with the resident alias. The wrap restores S and
    // the use shared with T. T's actual declaration still moves.
    let (trial, during) = image(second);
    assert!(trial.contains("#define TYPE(T) legacy::T"));
    let words = trial.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains("namespace legacy { struct S {}; } namespace acme { struct T {}; }"));
    assert_eq!(during.kept(), [wrapped]);
    // The restored macro now fails to find T. Only the newly judged
    // original image can keep both keys and publish an empty patch.
    let (base, last) = image(withdrawal);
    assert_eq!(base, source);
    assert_eq!(last.kept().len(), 2);
    assert!(last.kept().contains(&wrapped));
    assert_eq!(get_str(&result, "stop_reason"), Some("base_verified"));
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
    assert_eq!(Declared::from_bytes(&fs::read(path).unwrap()).unwrap().kept(), last.kept());
}

/// The refused joint declaration keeps y even when g moves. Rewriting
/// its reference to `::legacy::y` cannot make that declaration move.
#[test]
fn wp465_kv_held_selected_reference_cannot_release_a_held_declaration() {
    check_declarations("reference", "namespace legacy { int g(){return y;} }\n");
}

/// No use of y at all. The ordinary hold, the pin, and the policy stays
/// must all be in the declaration used by the judge and published to disk.
#[test]
fn wp465_kv_held_judge_and_publication_keep_the_base_hold() {
    check_declarations("base", "");
}

fn declarations(extra: &str) -> String {
    format!(
        "#define PV(e) ((e) + e##v)
namespace legacy {{ inline int k = 1; inline int kv = 2; }}
int main() {{ return PV(legacy::k) - 3; }}
namespace legacy {{ int spare; }}
namespace legacy {{ int x,y; }}
{extra}"
    )
}

// WP-561 must restore the two movers (spare and g) and the one mover
// (spare) respectively. Replanning for k separates kv, so its pasted use
// rejects m.cpp and the withdrawal takes every write in that reader.
#[test]
fn wp465_known_loss_pasted_kv_with_reference_withdraws_two_movers() {
    check_paste_loss("reference", "namespace legacy { int g(){return y;} }\n");
}

#[test]
fn wp465_known_loss_pasted_kv_without_reference_withdraws_one_mover() {
    check_paste_loss("base", "");
}

fn check_paste_loss(tag: &str, extra: &str) {
    let root = test_root(&format!("wp465-loss-{tag}"));
    let source = declarations(extra);
    let declared = root.join("published.decl");
    let result = run_with_options(
        &root,
        "6",
        &source,
        "stay legacy::x\n",
        &[],
        &["--site-ladders", "--no-old-spelling-aliases", "--declared", declared.to_str().unwrap()],
    );
    let ladder = report(&result);
    assert_eq!(get_str(&result, "stop_reason"), Some("base_verified"));
    assert_eq!(get_u64(&result, "judge_rounds"), Some(2));
    let sides = result.get("sides").unwrap();
    assert!(rows(sides, "movers").is_empty());
    let kept = rows(sides, "stayers")
        .iter()
        .map(|key| Digest::from_hex(key.as_str().unwrap()).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(kept.len(), 5 + usize::from(!extra.is_empty()));
    assert_eq!(Declared::from_bytes(&fs::read(declared).unwrap()).unwrap().kept(), kept);
    let [pin] = rows(ladder, "pins") else { panic!("expected k pin") };
    let [initial, reject, last] = rows(ladder, "blame") else { panic!("expected three images") };
    assert_eq!(pin.get("verify_round"), initial.get("verify_round"));
    assert_eq!(rows(pin, "classes"), [Value::Str("pasted".into())]);
    assert_eq!(rows(ladder, "replans").len(), 1);
    let [failure] = rows(reject, "refutations") else { panic!("expected one diagnostic") };
    assert_eq!(failure.get("reader"), unit(&result, "m.cpp").get("observer"));
    assert_eq!(get_str(failure, "reason"), Some("diagnostic"));
    assert_eq!(get_str(failure, "blame"), Some("unattributed"));
    assert_eq!(
        get_str(failure.get("evidence").unwrap(), "message"),
        Some("no member named 'kv' in namespace 'legacy'")
    );
    let [event] = rows(ladder.get("withdrawal").unwrap(), "events") else {
        panic!("expected withdrawal")
    };
    assert_eq!(event.get("verify_round"), reject.get("verify_round"));
    assert_eq!(
        rows(event, "rejected_readers"),
        std::slice::from_ref(failure.get("reader").unwrap())
    );
    assert!(rows(last, "refutations").is_empty());
    let stay = fs::read_to_string(root.join("store/stay-explain.2")).unwrap();
    assert!(stay.contains("S6\tpin\tlegacy::k\t"));
    assert!(stay.contains("S8\tverify_rejected\tlegacy::kv\t"));
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), &["m.cpp"], "");
}

fn check_declarations(tag: &str, extra: &str) {
    let root = test_root(&format!("wp465-declarations-{tag}"));
    let source = declarations(extra);
    let decl_file = root.join("published.decl");
    let summary = run_with_options(
        &root,
        "6",
        &source,
        "stay legacy::x\nstay legacy::kv\n",
        &[],
        &["--site-ladders", "--no-old-spelling-aliases", "--declared", decl_file.to_str().unwrap()],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int spare; }"), "{patch}");
    assert!(patch.contains(" namespace legacy { int x,y; }"), "{patch}");
    if !extra.is_empty() {
        assert!(patch.contains("+namespace acme { int g(){return ::legacy::y;} }"), "{patch}");
    }
    let sides = summary.get("sides").unwrap();
    let keys = |name| sides.get(name).unwrap().as_array().unwrap();
    assert_eq!(keys("movers").len(), 1 + usize::from(!extra.is_empty()));
    let kept: Vec<_> = keys("stayers")
        .iter()
        .map(|key| Digest::from_hex(key.as_str().unwrap()).unwrap())
        .collect();
    assert_eq!(kept.len(), 4);
    let causes = fs::read_to_string(root.join("store/stay-explain.2")).unwrap();
    for (reason, name) in
        [("pin", "k"), ("policy", "kv"), ("policy", "x"), ("stay_not_honoured", "y")]
    {
        let key = causes
            .lines()
            .find(|line| line.contains(&format!("\t{reason}\tlegacy::{name}\t")))
            .unwrap_or_else(|| panic!("{causes}"))
            .split('\t')
            .nth(3)
            .unwrap();
        assert!(kept.contains(&Digest::from_hex(key).unwrap()));
    }
    let published = Declared::from_bytes(&fs::read(decl_file).unwrap()).unwrap();
    assert_eq!(published.kept(), kept);
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let id = |v: &Value, field| Digest::from_hex(get_str(v, field).unwrap()).unwrap();
    let round = rounds_of(&summary)[0].get("publication").unwrap();
    let reader = id(unit(&summary, "m.cpp"), "observer");
    let raw = store
        .read_shard(
            &id(&summary, "plan"),
            Phase::Verify,
            get_u64(round, "verify_round").unwrap(),
            &reader,
        )
        .unwrap()
        .unwrap();
    let binding = Shard::from_bytes(&raw).unwrap().binding.unwrap();
    let judged = store.read_declared(&binding.declared).unwrap().unwrap();
    assert_eq!(Declared::from_bytes(&judged).unwrap().kept(), kept);
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
}

#[test]
fn wp465_nested_members_follow_the_root_even_when_a_use_is_rewritten() {
    for (tag, opening) in [
        ("nested", "namespace legacy { namespace detail { int x,y; } }"),
        ("compact", "namespace legacy::detail { int x,y; }"),
    ] {
        let root = test_root(&format!("wp465-{tag}"));
        let source = format!("{opening}\nnamespace legacy {{ int g(){{return detail::y;}} }}\n");
        let decl_file = root.join("published.decl");
        let s = run_with_options(
            &root,
            "6",
            &source,
            "stay legacy::detail::x\n",
            &[],
            &["--site-ladders", "--declared", decl_file.to_str().unwrap()],
        );
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains(&format!(" {opening}\n")), "{patch}");
        assert!(
            patch.contains("+namespace acme { int g(){return ::legacy::detail::y;} }"),
            "{patch}"
        );
        let census = s.get("stayer_census").unwrap();
        assert_eq!(get_u64(census, "movers"), Some(1));
        assert_eq!(get_u64(census, "stayers"), Some(2));
        assert_eq!(Declared::from_bytes(&fs::read(decl_file).unwrap()).unwrap().kept().len(), 2);
        wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
    }
}

#[test]
fn wp465_a_leading_cut_moves_the_declaration_without_a_root_rename() {
    let root = test_root("wp465-cut");
    let decl_file = root.join("published.decl");
    let s = run_with_options(
        &root,
        "6",
        "#define L legacy\nnamespace L { int x; int z; }\n",
        "stay legacy::x\n",
        &[],
        &["--site-ladders", "--declared", decl_file.to_str().unwrap()],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace L { int x; } namespace acme { int z; }"), "{patch}");
    let census = s.get("stayer_census").unwrap();
    assert_eq!(get_u64(census, "movers"), Some(1));
    assert_eq!(get_u64(census, "stayers"), Some(1));
    assert_eq!(Declared::from_bytes(&fs::read(decl_file).unwrap()).unwrap().kept().len(), 1);
    wp343_compile_image("wp465-cut", &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
}
