use super::{Fixture, assert_verdict, groups, image, oracle, outcome, proc, states};

#[test]
fn wp336_written_conversion_selects_a_different_overload() {
    let source = "template<class...> using void_t = void;
        struct S { operator void*() { return nullptr; } };
        struct X { using conv = int; };
        template<class T> auto select(S s, T, int)
            -> decltype(s.operator void_t<typename T::conv>*(), 1) { return 1; }
        template<class T> int select(S, T, long) { return 8; }
        int main() { return select(S{}, X{}, 0); }";
    let fixture = Fixture::new("wp336-written-conversion");
    fixture.write("s/main.cpp", source);
    fixture.write("post/main.cpp", &source.replace("T::conv", "T::missing"));
    fixture.db(&["main.cpp"]);
    for (dir, expected) in [("s", 1), ("post", 8)] {
        let binary = fixture.path(dir).join("program");
        let mut clang = oracle::oracle().link();
        clang.current_dir(fixture.path(dir)).args(["-std=c++17", "main.cpp", "-o"]).arg(&binary);
        let built = outcome(clang.output());
        assert_eq!(built.code(), Some(0), "{dir}: {built:?}");
        let ran = outcome(proc::built(&binary).output());
        assert_eq!(ran.code(), Some(expected), "{dir}: {ran:?}");
    }

    let plan = fixture.parse();
    let mut scratch = Vec::new();
    let (out, report) = fixture.verify_report(&plan, &image(&fixture, &mut scratch));
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0]);
    assert!(groups(&report).iter().any(|(kind, name)| {
        kind == "changed"
            && name == "template <class> decltype(s.operator void *() , 1) select(S, type-parameter-0-0, int)"
    }), "{out:?}");
}
