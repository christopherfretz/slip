//! An expansion of the same body can resolve directly in one reader and
//! acquire its selected callee at instantiation in another.
use super::wp438_judge::run_with_options;
use super::*;

#[test]
fn wp536_shared_body_moves_when_the_ladder_reaches_verification() {
    let header = "namespace legacy::detail { template<class T> int take(T &) { return 1; } }\n\
        int check(const char*,int,int);\n\
        #define INNER(v, m) check(\"\", v, m)\n\
        #define OUTER(e, m) INNER(legacy::detail::take(e), m)\n";
    let template = "#include \"t.h\"\ntemplate<class T> int use(T x){ return OUTER(x, 1); }\n\
        template int use<int>(int);\n";
    let concrete = "#include \"t.h\"\nint run(int x){ return OUTER(x, 1); }\n";
    for flags in [&[][..], &["--site-ladders"][..]] {
        let root = test_root("wp536-shared");
        let summary = run_with_options(
            &root,
            "10",
            concrete,
            "",
            &[("t.h", header), ("b.cpp", template)],
            flags,
        );
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        if flags.is_empty() {
            // The ordinary planner declines the unnamed anchor before
            // verification. The spelling comparison cannot override that.
            let first = &wp463_ladders::rows(&summary, "rounds")[0];
            assert_eq!(
                get_u64(first.get("sites_by_reason").unwrap(), "spell_rejected:anchor_unnamed"),
                Some(1)
            );
            assert_eq!(get_u64(&summary, "pins_added"), Some(1));
            assert!(patch.is_empty());
            continue;
        }
        assert_eq!(get_u64(&summary, "pins_added"), Some(0));
        assert!(patch.contains("namespace acme::detail"), "{patch}");
        assert!(patch.contains("INNER(") && patch.contains("acme::detail::take"), "{patch}");
    }
}
