//! Review probe (WP-525 r2): the verify pre-image snapshot (main's verify
//! reuse) is built in production with discard marks OFF since this PR. Check
//! the main test's fixture round-trips `spec_misses` (DiscardedNoKey included)
//! through `verify_snapshot` / `with_verify_snapshot` with marks off too, and
//! that the restored misses equal the marks-on ones.

use slip_kiln::{ParseOptions, parse_observer_with, with_verify_snapshot};
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase};

#[test]
fn zz_wp525_r2_verify_snapshot_marks_off_keeps_dnk() {
    let root = std::env::temp_dir().join(format!("zz-wp525-r2-snap-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let src = r"
            template<class T> struct Pick { using type = T; };
            template<class T> using pick_t = typename Pick<T>::type;
            template<class T> void pick(T, pick_t<T> *) {}
            void pick(...) {}
            #define ARG 1
            void use() { pick(0, ARG); }
            template<class...> using Void = void;
            template<class T> T &&dv();
            struct Agg { using X = Agg; };
            template<class T, class = void> struct P {};
            template<class T> struct P<T, Void<decltype(dv<T *>()->~X())>> {};
            P<int> probe;
        ";
    std::fs::write(root.join("main.cpp"), src).unwrap();
    let o = Observer {
        id: Digest([7; 32]),
        command: Command {
            directory: root.to_str().unwrap().as_bytes().to_vec(),
            argv: ["clang++", "-std=c++20", "main.cpp"].iter().map(|a| a.as_bytes().to_vec()).collect(),
            env: Vec::new(),
        },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    };
    let mut seen = Vec::new();
    for marks in [true, false] {
        let mut options = ParseOptions::default();
        options.pp_record = true;
        options.written = true;
        options.discard_marks = marks;
        let (shard, value) = parse_observer_with(&o, Phase::Map, 0, options, |unit| {
            let refs = &unit.ast().written_refs;
            (
                unit.verify_snapshot().unwrap(),
                format!("{:?}", refs.spec_misses()),
                refs.spec_misses().iter().filter(|m| format!("{:?}", m.frame) == "DiscardedNoKey").count(),
                refs.subst_discard_marked_len(),
            )
        })
        .unwrap();
        let (bytes, misses, dnk, marked) = value.unwrap();
        let inputs = shard.inputs.unwrap();
        let restored = with_verify_snapshot(&o, &inputs, &bytes, |unit| {
            format!("{:?}", unit.ast().written_refs.spec_misses())
        })
        .expect("snapshot restores");
        println!("ZZSNAP marks={marks} marked={marked} dnk={dnk} snapshot_bytes={} restored_eq={}", bytes.len(), restored == misses);
        assert!(dnk > 0);
        assert_eq!(restored, misses);
        seen.push(misses);
    }
    assert_eq!(seen[0], seen[1], "spec_misses identical marks on vs off");
    std::fs::remove_dir_all(&root).ok();
}
