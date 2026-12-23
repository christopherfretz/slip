//! WP-631: an image in which an instantiated class defines a friend that is
//! declared outside it too. The move makes the call of `hit` consider
//! `acme::hit`, whose parameter's class is instantiated for that and defines
//! `flag` before `late` is initialized: 7 becomes 50. In the second program
//! a candidate of `acme::f` that is not chosen instantiates the class in the
//! moved image alone, and the weak `flag` is then defined: 7 becomes 50. No
//! mode publishes either.
use super::wp438_judge::run_with_standard;
use super::*;

const DEP: &str = "struct Tag { friend constexpr int flag(Tag); };
template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };
namespace legacy { }
namespace acme { inline int hit(const Inj<int>&) { return 1; } }
struct A { template <class T> A(T) { } };
inline int hit(A) { return 0; }
";
const SOURCE: &str = "#include \"dep/inj.h\"
namespace legacy { struct E { int v; }; }
int x = hit(legacy::E{});
extern int late; int look() { return late; }
int early = look();
int late = flag(Tag{});
int z = sizeof(Inj<int>);
int main() { return early == 0 ? 7 : 50; }
";

const WEAK_DEP: &str = "__attribute__((weak)) int flag(int);
template <class T> struct Inj { friend int flag(int) { return 50; } };
namespace legacy { }
namespace acme { template <class T> inline auto g() { (void)sizeof(Inj<T>); return 0; }
template <class T> auto f(T, long) -> decltype(g<T>()) { return 50; } }
";
const WEAK: &str = "#include \"dep/inj.h\"
namespace legacy { struct E { int v; }; inline int f(E, short) { return 7; }
template <class T> int h(T t) { return f(t, 0); } }
int r = legacy::h(legacy::E{});
int main() { return flag ? flag(0) : 7; }
";

#[test]
fn wp631_no_mode_publishes_a_friend_defined_by_an_instantiation() {
    no_mode_publishes("friend", DEP, SOURCE, "flag(Tag)");
}

#[test]
fn wp631_no_mode_publishes_a_friend_that_one_image_has_alone() {
    no_mode_publishes("weak", WEAK_DEP, WEAK, "flag(int)");
}

fn no_mode_publishes(name: &str, dep: &str, source: &str, friend: &str) {
    for std in ["c++17", "c++20", "c++23"] {
        for (mode, options) in [("ordinary", &[][..]), ("ladders", &["--site-ladders"][..])] {
            let root = test_root(&format!("wp631-{name}-{mode}-{}", &std[3..]));
            let summary =
                run_with_standard(&root, "", source, "", &[("dep/inj.h", dep)], options, std);
            let patch = fs::read_to_string(root.join("final.patch")).unwrap();
            assert!(patch.is_empty(), "{mode} {std}\n{patch}");
            let rows: Vec<_> = rounds_of(&summary)
                .iter()
                .filter_map(|r| r.get("publication")?.get("unplaced")?.as_array())
                .flatten()
                .collect();
            // The ladders can refuse the site before the gate sees the image;
            // the evidence of their blame then has the cause.
            let blamed = format!("{summary:?}").contains("unaccounted effects/injected-friend");
            assert!(!rows.is_empty() || (mode == "ladders" && blamed), "{mode} {std}: {summary:?}");
            for row in rows {
                assert!(get_str(row, "main").unwrap().ends_with("/m.cpp"), "{row:?}");
                assert_eq!(get_str(row, "finding"), Some("side_effect_unplaced"));
                assert!(get_str(row, "name").unwrap().contains(friend), "{row:?}");
                assert_eq!(get_str(row, "cause"), Some("unaccounted effects/injected-friend"));
            }
        }
    }
}
