//! WP-1100, `docs/wp/WP-1100.md`: what the front end's WP-6988 brings to a run that decides by
//! the outcome digest. An explicit specialization in an unnamed namespace stays with its
//! template. The run lists it, and the front end refused the list. The programs of a named
//! namespace, which it took before, are here beside them.
use super::super::emitted_images::{compiled_by, gccs};
use super::super::wp438_judge::run_to_end;
use super::wp982::{items, published};
use super::*;

struct Program<'a> {
    tag: &'a str,
    /// The steps file.
    steps: &'a str,
    /// `dep/dep.h`, which is read-only.
    dep: &'a str,
    main: &'a str,
    more: &'a [(&'a str, &'a str)],
}

/// Clang at C++23 and each GCC that is there at gnu++23.
fn compilers(test: &str) -> Vec<(Compiler, &'static str)> {
    let gccs = gccs(test).into_iter().map(|gcc| (gcc, "gnu++23"));
    std::iter::once((clang(), "c++23")).chain(gccs).collect()
}

impl Program<'_> {
    /// The digest alone decides, in at most three judgments.
    fn run(&self, compiler: &Compiler, standard: &str) -> Ended {
        let at = format!("wp1100-{}-{}-{standard}", self.tag, compiler.name);
        let root = test_root(&at);
        let tools = test_root(&format!("{at}-rounds"));
        let rounds = tools.join("rounds");
        let own = ["--rounds-dir", rounds.to_str().unwrap()];
        let options = [&JUDGED[..], &ONLY, &own].concat();
        let files = [&[("dep/dep.h", self.dep)], self.more].concat();
        let parse = (&options[..], standard);
        let (code, out, summary) =
            run_to_end(&root, "3", self.main, self.steps, &files, parse, |db| {
                compiled_by(db, compiler.path.to_str().unwrap());
            });
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        let said = fs::read_to_string(root.join("summary.json")).unwrap();
        let conflicts = fs::read(rounds.join("conflicts.json")).ok();
        let conflicts = conflicts.map(|list| json::parse(&list).unwrap());
        Ended { code, ran: Ran { at, root, summary, patch, said }, out, conflicts, tools }
    }

    /// The one reader is accepted by an equal digest. The published `m.cpp` is `image`, byte
    /// for byte, and no other file changes. The program returns `value` before and after.
    fn published_as(&self, test: &str, image: &str, value: i32) {
        self.published_by("decided_by_digest", test, image, value);
    }

    fn published_by(&self, decided: &str, test: &str, image: &str, value: i32) {
        for (compiler, standard) in compilers(test) {
            let ended = self.run(&compiler, standard);
            let at = format!("{}: {}", ended.ran.at, ended.out);
            published(&ended, &compiler, standard, [value, value]);
            assert_eq!(ended.count(decided), Some(1), "{at}");
            assert!(ended.reasons().is_empty(), "{at}");
            assert_eq!(ended.image("m.cpp"), image, "{at}");
            for (file, text) in [&[("dep/dep.h", self.dep)], self.more].concat() {
                assert_eq!(ended.image(file), text, "{file}, {at}");
            }
        }
    }
}

const WHOLE: &str = "stay legacy::vend::*\n";
/// `legacy::vend` is read-only, and the function that moves calls one of it.
const USES: &str = "#include \"dep/dep.h\"
namespace legacy { inline int use() { return vend::seven(); } }
int main() { return legacy::use(); }\n";
const USES_IMAGE: &str = "#include \"dep/dep.h\"
namespace acme { inline int use() { return ::legacy::vend::seven(); } }
int main() { return acme::use(); }\n";

/// The front end took this list before too.
#[test]
fn wp1100_a_specialization_in_a_named_namespace_that_stays_whole_is_published() {
    let main = "namespace legacy { namespace vend {
template <class T> struct Tag { static int v() { return 1; } };
template <> struct Tag<int> { static int v() { return 7; } };
}
inline int use() { return vend::Tag<int>::v(); }
}
int main() { return legacy::use(); }\n";
    let image = "namespace acme { } namespace legacy { namespace vend {
template <class T> struct Tag { static int v() { return 1; } };
template <> struct Tag<int> { static int v() { return 7; } };
} } namespace acme {
inline int use() { return ::legacy::vend::Tag<int>::v(); }
}
int main() { return acme::use(); }\n";
    let program = Program { tag: "named", steps: WHOLE, dep: "", main, more: &[] };
    let test = "wp1100_a_specialization_in_a_named_namespace_that_stays_whole_is_published";
    program.published_as(test, image, 7);
}

/// The template is in a read-only header, and its specialization in an opening of the file
/// that is edited. In a named namespace the front end took the list before. In an unnamed one
/// it was `InvalidRetainedSpecialization`.
#[test]
fn wp1100_a_specialization_in_the_opening_of_another_file_is_published() {
    let test = "wp1100_a_specialization_in_the_opening_of_another_file_is_published";
    for (tag, open, close) in [("opening", "", ""), ("opening-unnamed", "namespace { ", "} ")] {
        let dep = format!(
            "#pragma once
namespace legacy {{ namespace vend {{ {open}
template <class T> struct Tag {{ static int v() {{ return 1; }} }};
{close}}} }}\n"
        );
        let vend = format!(
            "namespace vend {{ {open}
template <> struct Tag<int> {{ static int v() {{ return 7; }} }};
{close}
inline int seven() {{ return Tag<int>::v(); }}
}}"
        );
        let main = format!(
            "#include \"dep/dep.h\"
namespace legacy {{ {vend}
inline int use() {{ return vend::seven(); }}
}}
int main() {{ return legacy::use(); }}\n"
        );
        let image = format!(
            "#include \"dep/dep.h\"
namespace acme {{ }} namespace legacy {{ {vend} }} namespace acme {{
inline int use() {{ return ::legacy::vend::seven(); }}
}}
int main() {{ return acme::use(); }}\n"
        );
        let program = Program { tag, steps: WHOLE, dep: &dep, main: &main, more: &[] };
        program.published_as(test, &image, 7);
    }
}

/// A class, a function and a variable template, each with its specialization, in an unnamed
/// namespace of a read-only header. The list was `InvalidRetainedSpecialization` before.
#[test]
fn wp1100_a_read_only_specialization_in_an_unnamed_namespace_is_published() {
    let test = "wp1100_a_read_only_specialization_in_an_unnamed_namespace_is_published";
    for (tag, templates, seven) in [
        (
            "unnamed-class",
            "template <class T> struct Tag { static int v() { return 1; } };
template <> struct Tag<int> { static int v() { return 7; } };",
            "Tag<int>::v()",
        ),
        (
            "unnamed-function",
            "template <class T> int v() { return 1; }
template <> int v<int>() { return 7; }",
            "v<int>()",
        ),
        (
            "unnamed-variable",
            "template <class T> int v = 1;
template <> int v<int> = 7;",
            "v<int>",
        ),
    ] {
        let dep = format!(
            "#pragma once
namespace legacy {{ namespace vend {{ namespace {{
{templates}
}}
inline int seven() {{ return {seven}; }}
}} }}\n"
        );
        let program = Program { tag, steps: "", dep: &dep, main: USES, more: &[] };
        program.published_as(test, USES_IMAGE, 7);
    }
}

/// The friend is bound to its class: a declaration in the namespace names it, and the class
/// says whether it stays. The list with its specialization was refused before. The records have
/// no place for the friend as the class injects it, and the equal digest overrules them.
#[test]
fn wp1100_a_specialization_of_a_friend_of_a_class_that_stays_is_published() {
    let dep = "#pragma once
namespace legacy { namespace vend { namespace {
template <class T> struct H { template <class U> friend int g(H, U) { return 1; } };
H<int> h;
template <class U> int g(H<int>, U);
template <> int g<long>(H<int>, long) { return 7; }
}
inline int seven() { return g(h, 0L); }
} }\n";
    let program = Program { tag: "friend", steps: "", dep, main: USES, more: &[] };
    let test = "wp1100_a_specialization_of_a_friend_of_a_class_that_stays_is_published";
    program.published_by("decided_by_digest_over_records", test, USES_IMAGE, 7);
}

/// The steps file names the class alone, and the function template that it befriends stays
/// with it. The front end took this list before too.
#[test]
fn wp1100_a_friend_template_stays_with_its_class() {
    let class = "template <class T> class Box {
  T v;
public:
  explicit Box(T n) : v(n) {}
  template <class U> friend int peek(const Box<U> &);
};
template <class U> int peek(const Box<U> &b) { return b.v; }";
    let main = format!(
        "namespace legacy {{
{class}
inline int use() {{ return peek(Box<int>(7)); }}
}}
int main() {{ return legacy::use(); }}\n"
    );
    let image = format!(
        "namespace acme {{
}} namespace legacy {{ {class} }} namespace acme {{
inline int use() {{ return ::legacy::peek(::legacy::Box<int>(7)); }}
}}
int main() {{ return acme::use(); }}\n"
    );
    let steps = "stay legacy::Box\n";
    let program = Program { tag: "befriended", steps, dep: "", main: &main, more: &[] };
    program.published_as("wp1100_a_friend_template_stays_with_its_class", &image, 7);
}

/// A step that keeps a specialization keeps its template too, so the run never asks the front
/// end for one without the other. `moves` on the template does not part them.
#[test]
fn wp1100_a_template_stays_with_the_specialization_that_a_step_names() {
    let tags = "template <class T> struct Tag { static int v() { return 1; } };
template <> struct Tag<int> { static int v() { return 7; } };";
    let main = format!(
        "namespace legacy {{
{tags}
inline int use() {{ return Tag<int>::v() + Tag<long>::v(); }}
}}
int main() {{ return legacy::use(); }}\n"
    );
    let image = format!(
        "namespace acme {{
}} namespace legacy {{ {tags} }} namespace acme {{
inline int use() {{ return ::legacy::Tag<int>::v() + ::legacy::Tag<long>::v(); }}
}}
int main() {{ return acme::use(); }}\n"
    );
    let test = "wp1100_a_template_stays_with_the_specialization_that_a_step_names";
    for (tag, steps) in [
        ("step", "stay legacy::Tag<int>\n"),
        ("step-moves", "stay legacy::Tag<int>\nmoves legacy::Tag\n"),
    ] {
        let program = Program { tag, steps, dep: "", main: &main, more: &[] };
        program.published_as(test, &image, 8);
    }
}

/// The template is in a file that the run owns, and its specialization in a read-only header.
/// The template stays for it, also against a step, and so the digest is equal. The list was
/// `InvalidRetainedSpecialization` before.
#[test]
fn wp1100_an_owned_template_stays_with_its_read_only_specialization() {
    let own = "#pragma once
namespace legacy { namespace {
template <class T> struct Tag { static int v() { return 1; } };
} }\n";
    let dep = "#pragma once
#include \"../own.h\"
namespace legacy { namespace {
template <> struct Tag<int> { static int v() { return 7; } };
}
inline int seven() { return Tag<int>::v(); } }\n";
    let [main, image] = [USES, USES_IMAGE].map(|text| text.replace("vend::", ""));
    let steps = "moves legacy::(anonymous namespace)::Tag\n";
    let test = "wp1100_an_owned_template_stays_with_its_read_only_specialization";
    for (tag, steps) in [("owned-template", ""), ("owned-template-moves", steps)] {
        let more = [("own.h", own)];
        let program = Program { tag, steps, dep, main: &main, more: &more };
        program.published_as(test, &image, 7);
    }
}

/// The control: a specialization stays, and a function that moves names its template, which has
/// no path there. Nothing is published at either pin, and the run says that the template is
/// tied to the specialization. What the front end says of a template that moves without it is
/// in the tests of `outcome_map.rs`.
#[test]
fn wp1100_a_use_of_a_template_that_its_specialization_keeps_is_refused() {
    let main = "namespace legacy { namespace {
template <class T> struct Tag { static int v() { return 1; } };
template <> struct Tag<int> { static int v() { return 7; } };
}
inline int use() { return Tag<int>::v() + Tag<long>::v(); }
}
int main() { return legacy::use(); }\n";
    let steps = "stay legacy::(anonymous namespace)::Tag<int>\n";
    let program = Program { tag: "tied", steps, dep: "", main, more: &[] };
    let test = "wp1100_a_use_of_a_template_that_its_specialization_keeps_is_refused";
    for (compiler, standard) in compilers(test) {
        let ended = program.run(&compiler, standard);
        let expected = [["spelling", "sema_no_template_named"], ["stay", "stay_spreads"]];
        assert_eq!(items(&ended), expected, "{}", ended.out);
        let listed = rows(ended.conflicts.as_ref().unwrap(), "items").iter();
        let spreads = listed.filter(|item| get_str(item, "kind") == Some("stay_spreads"));
        let said: Vec<_> = spreads.map(|item| get_str(item, "message").unwrap()).collect();
        let [said] = said[..] else { panic!("{said:?}") };
        assert!(said.starts_with("`legacy::(anonymous namespace)::Tag<int>` stays"), "{said}");
    }
}
