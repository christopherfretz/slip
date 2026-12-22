//! A macro body can have two subjects. Resetting the body for a wrap
//! does not mean the other subject's declaration stayed behind.
use super::wp438_judge::run_with_options;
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
