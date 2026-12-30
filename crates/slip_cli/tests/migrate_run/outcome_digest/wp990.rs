use super::wp979::{PARTS, overruled};
use super::wp982::{LINE, Run, first_line, spelled};
use super::*;

const TEXTS: &str = "#define STR(x) (sizeof(x) ? #x : \"\")
inline void report(const char *) {}
template <class T> const char *who() { return __PRETTY_FUNCTION__; }\n";

const W: &str = "namespace acme {
struct OS { static constexpr int bits = 3; };
template <class T> struct limit { static constexpr int value = 8; };
}\n";
const T: &str = "#pragma once\n#include \"dep/dep.h\"\nnamespace acme {
template <class T> struct Info { static_assert(T::bits < limit<T>::value, \"x\"); };
}\n";

fn asserts(says: &str) -> String {
    format!("#include \"dep/dep.h\"
namespace legacy {{ enum Kind {{ A, B }}; bool operator<(Kind, acme::OS); struct U {{ int n; }}; }}
#include \"dep/t.h\"
namespace legacy {{
bool operator<(Kind, acme::OS) {{ return true; }}
int says() {{ {says} return 0; }}
}}
int main() {{ return sizeof(acme::Info<acme::OS>) - 1 + !(legacy::A < acme::OS()) + legacy::says(); }}\n")
}

const DIRECTIVE_DEP: &str = "namespace legacy::part::shared {
class Info { public: int v() const { return 1; } };
}\n";
fn directive(says: &str) -> String {
    format!(
        "#include \"dep/dep.h\"
#define SHARED part::shared
namespace legacy::part::shared {{ struct Own {{ int n; }}; }}
namespace legacy {{
struct U {{ int n; }};
using namespace SHARED;
int own(const Info *i) {{ return i ? i->v() : Own{{0}}.n; }}
int says() {{ {says} return 0; }}
}}
int main() {{ return legacy::own(nullptr) + legacy::says(); }}\n"
    )
}

#[test]
fn wp990_probe() {
    let says =
        [("equal", ""), ("spelled", "report(STR(legacy::U));"), ("name", "report(who<U>());")];
    std::thread::scope(|s| {
        for (tag, say) in says {
            for (p, dep, main, more) in [
                (
                    "asserts",
                    format!("#pragma once\n{TEXTS}{W}"),
                    asserts(say),
                    vec![("dep/t.h", T)],
                ),
                (
                    "directive",
                    format!("#pragma once\n{TEXTS}{DIRECTIVE_DEP}"),
                    directive(say),
                    vec![],
                ),
            ] {
                s.spawn(move || {
                    for policy in ["", LINE] {
                        if tag != "name" && policy == LINE {
                            continue;
                        }
                        for mode in [&FIRST[..], &ONLY[..], &["--outcome-digest", "off"][..]] {
                            let t = format!("{p}-{tag}");
                            let run = Run { tag: &t, dep: &dep, main: &main, policy, more: &more };
                            let e = run.run("c++17", mode);
                            let mut o = format!(
                                "== {t} {mode:?} line={}: code {}\n  {}\n",
                                !policy.is_empty(),
                                e.code,
                                first_line(&e)
                            );
                            if let Some(c) = &e.conflicts {
                                for i in rows(c, "items") {
                                    o += &format!(
                                        "  item {:?} {:?}\n",
                                        what(i),
                                        get_str(i, "message")
                                    );
                                }
                            }
                            if mode[1] != "off" {
                                for k in ["digest_table"] {
                                    o += &format!("  {k} {:?}\n", get_field(&e.ran.summary, k));
                                }
                                o += &format!(
                                    "  parts {:?} over {:?} spelled {:?}\n",
                                    PARTS.map(|k| e.count(k)),
                                    overruled(&e),
                                    get_field(&e.ran.summary, "accepted_spelled_text")
                                        .map(|_| spelled(&e))
                                );
                                o += &format!(
                                    "  emitted {:?}\n",
                                    get_field(&e.ran.summary, "emitted")
                                );
                            }
                            println!("{o}");
                        }
                    }
                });
            }
        }
    });
}
