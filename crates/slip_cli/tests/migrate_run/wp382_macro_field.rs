//! `spec/landed/harness/WP-382.md`: the field `macro_edited_t2` of the summary, which
//! readers outside this repository ask for.
use super::*;

/// The run edits the replacement list of `GET` and counts nothing there.
#[test]
fn wp382_macro_edited_t2_is_present_and_zero() {
    let root = test_root("wp382-macro-field");
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    let header = "namespace legacy { inline int f() { return 1; } }\n#define GET() legacy::f()\n";
    fs::write(src.join("h.h"), header).unwrap();
    let main = "#include \"h.h\"\nint main() { return GET() == 1 ? 0 : 1; }\n";
    fs::write(src.join("m.cpp"), main).unwrap();
    let summary = run_migrate(&root, &src, &["m.cpp"], None, &[]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let image = fs::read_to_string(root.join("vfs.json")).unwrap();
    assert!(image.contains("h.h"), "the header is edited: {image}");
    assert_eq!(get_u64(&summary, "macro_edited_t2"), Some(0), "{summary:?}");
    let [round] = rounds_of(&summary) else { panic!("{summary:?}") };
    assert!(get_u64(round, "edits").unwrap() > 0, "{round:?}");
    assert_eq!(get_u64(round, "macro_edited_t2"), Some(0), "{round:?}");
}
