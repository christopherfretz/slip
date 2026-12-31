//! WP-961, `docs/wp/WP-961.md`, "The loop, as run": one pass, read the list, resolve by
//! steps, run again. Half of a namespace is read-only, and the destination is populated.
use super::case_scratch::Scratch;
use super::conflict_list::{id, items, what};
use super::conflict_resolutions::shell;
use super::emitted_images::{Compiler, gccs};
use super::one_pass::by_digest;
use super::wp463_ladders::rows;
use super::*;

const STANDARD: &str = "gnu++23";
const RENAME: &str = "rename legacy::Options Options_legacy class";
const STAY: &str = "stay legacy::isDigit(char)";

/// The tree. `legacy::isDigit` is the better match for the call in `port.h`, which finds
/// the one of `acme` before the move.
const FILES: [(&str, &str); 7] = [
    (
        "ro/acme.h",
        "#pragma once
namespace acme {
struct Options { int level = 1; };
constexpr bool isDigit(unsigned c) { return c < 10; }
inline int version() { return 3; }
}
",
    ),
    (
        "ro/legacy_base.h",
        "#pragma once
namespace legacy {
struct Base { int id = 7; };
inline int baseId(const Base &b) { return b.id; }
}
",
    ),
    (
        "src/options.h",
        "#pragma once
#include \"ro/acme.h\"
#include \"ro/legacy_base.h\"
namespace legacy {
struct Options {
  const char *name = \"none\";
  int depth = 2;
};
enum class Mode { Fast, Safe };
using Count = unsigned long;
constexpr int kLimit = 40;
}
",
    ),
    (
        "src/text.h",
        "#pragma once
#include \"src/options.h\"
namespace legacy {
inline bool isDigit(char c) { return c >= '0' && c <= '9'; }
inline int leading() { return isDigit('7') ? 1 : 0; }
Count digits(const char *text);
template <class T> T twice(T v) { return v + v; }
class Reader : public Base {
 public:
  explicit Reader(Options o) : options_(o) {}
  const Options &options() const { return options_; }
  int limit() const;
 private:
  Options options_;
};
namespace detail { inline int hidden(int v) { return v + kLimit; } }
}
",
    ),
    (
        "src/port.h",
        "#pragma once
#include \"src/text.h\"
namespace acme {
inline int ported() { return isDigit('7') ? 1 : 0; }
}
",
    ),
    (
        "src/text.cpp",
        "#include \"src/text.h\"
namespace legacy {
Count digits(const char *text) {
  Count n = 0;
  for (; *text; ++text) n += isDigit(*text) ? 1 : 0;
  return n;
}
int Reader::limit() const { return detail::hidden(options_.depth); }
}
",
    ),
    (
        "src/main.cpp",
        "#include \"src/port.h\"
extern \"C\" int printf(const char *, ...);
int main() {
  legacy::Options options;
  options.name = \"a,b2,c33\";
  legacy::Reader reader(options);
  printf(\"%lu %d\\n\", legacy::digits(reader.options().name), legacy::leading());
  printf(\"%d %d %d\\n\", reader.limit(), legacy::baseId(reader), legacy::twice(21));
  printf(\"%d %d %d\\n\", legacy::isDigit('x'), acme::isDigit(4u), acme::Options{}.level);
  printf(\"%d %d\\n\", acme::ported(), acme::version());
  printf(\"%d\\n\", legacy::Mode::Fast == legacy::Mode::Safe);
}
",
    ),
];

struct Tree<'a> {
    root: Scratch,
    compiler: &'a Compiler,
}

impl Tree<'_> {
    fn new<'a>(root: Scratch, compiler: &'a Compiler, files: &[(&str, &str)]) -> Tree<'a> {
        for (path, text) in files {
            let path = root.join("tree").join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let units = files.iter().map(|(path, _)| *path).filter(|path| path.contains(".cpp"));
        let units: Vec<_> = units.collect();
        write_cdb_standard(&root.join("tree"), &compiler.path, &units, STANDARD);
        Tree { root, compiler }
    }

    /// The run number `n` with the lines `steps`: its exit code and what it says.
    fn run(&self, n: u8, steps: Option<&str>) -> (i32, String) {
        let tree = self.root.join("tree");
        let mut args = os(&["migrate", "run", "--judged-control", "-j", "2"]);
        args.extend(os(&["--from", "legacy", "--to", "acme"]));
        let mut add = |flag: &str, path: PathBuf| args.extend([flag.into(), path.into()]);
        add("--db", tree.join("compile_commands.json"));
        add("--owned", tree.join("src"));
        add("--readonly", tree.join("ro"));
        add("--store", self.root.join("store"));
        add("--rounds-dir", self.root.join(format!("rounds-{n}")));
        add("--summary", self.root.join(format!("summary-{n}.json")));
        add("--relative-to", tree);
        add("--patch", self.root.join(format!("{n}.patch")));
        if let Some(steps) = steps {
            let file = self.root.join(format!("steps-{n}"));
            fs::write(&file, steps).unwrap();
            add("--steps", file);
        }
        let (code, out, err) = run_slip_env(&args, Some("1"));
        (code, format!("{out}\n{err}"))
    }

    fn texts(&self) -> Vec<String> {
        let read = |(path, _): &(&str, &str)| fs::read_to_string(self.root.join("tree").join(path));
        FILES.iter().map(|file| read(file).unwrap()).collect()
    }

    /// What the program prints that the compiler of the commands builds.
    fn prints(&self) -> String {
        let tree = self.root.join("tree");
        let mut build = (self.compiler.build)();
        build.arg(format!("-std={STANDARD}")).arg("-I").arg(&tree);
        build.args(["src/text.cpp", "src/main.cpp"].map(|unit| tree.join(unit)));
        let program = self.root.join("program");
        let out = build.arg("-o").arg(&program).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(proc::program(&program).output().unwrap().stdout).unwrap()
    }
}

#[test]
fn wp961_one_pass_the_list_the_steps_and_the_run_again() {
    let _judge = by_digest();
    for compiler in gccs("the loop of one pass") {
        let tree = Tree::new(test_root(&format!("wp961-{}", compiler.name)), &compiler, &FILES);
        let (texts, prints) = (tree.texts(), tree.prints());
        assert_eq!(prints, "3 1\n42 7 42\n0 1 1\n0 3\n0\n");

        // Run 1: the two causes, and what each can be answered with.
        let (code, said) = tree.run(1, None);
        assert_eq!(code, 1, "{said}");
        assert!(said.contains("conflicts: nothing is published; "), "{said}");
        assert_eq!(tree.texts(), texts);
        assert!(!tree.root.join("1.patch").exists());
        let list = fs::read(tree.root.join("rounds-1/conflicts.json")).unwrap();
        let list = json::parse(&list).unwrap();
        let (roots, rest): (Vec<_>, Vec<_>) =
            items(&list).iter().partition(|item| get_str(item, "after").is_none());
        let [class, function] = roots[..] else { panic!("{list:?}") };
        assert_eq!(what(class)[..3], ["collision/declaration", "sema_redefinition", "conflict"]);
        // No record has the unit of the function of `acme` that the call found (WP-945).
        assert_eq!(what(function)[..3], ["proof", "denotes_other", "gap"]);
        // The other errors of the readers that the class stops. Each is a `gap` of its own.
        for item in &rest {
            assert_eq!(what(item)[2], "gap");
            assert_eq!(get_str(item, "after"), Some(id(class)));
        }
        let lines = |item| -> Vec<_> {
            let all = rows(item, "resolutions").iter();
            all.map(|step| get_str(step, "line").unwrap().to_owned()).collect()
        };
        assert_eq!(lines(class), [RENAME, "stay legacy::Options"]);
        assert_eq!(lines(function), [STAY, "rename legacy::isDigit isDigit_legacy function"]);
        let proposed = fs::read_to_string(tree.root.join("rounds-1/steps.proposed")).unwrap();
        assert_eq!(proposed, format!("{RENAME}\n{}\n", lines(function)[0]));

        // The run checks a rename and never does it. It is the command of the list that does.
        let steps = format!("{RENAME}\n{STAY}\n");
        let command = get_str(&rows(class, "resolutions")[0], "command").unwrap();
        let (code, said) = tree.run(2, Some(&steps));
        assert_eq!(code, 3, "{said}");
        assert!(said.contains("is not applied: `legacy::Options` is still there; run\n"), "{said}");
        assert_eq!(tree.texts(), texts);
        let (code, said) = shell(&tree.root, command);
        assert_eq!(code, 0, "{command}\n{said}");
        assert_eq!(tree.prints(), prints);

        // Run 2: all but the function that stays is published.
        let (code, said) = tree.run(2, Some(&steps));
        assert_eq!(code, 0, "{said}");
        assert!(said.contains("moved 9/10, declared stays 1, waived 0"), "{said}");
        assert!(said.contains(&format!("checked: {RENAME}")), "{said}");
        assert!(said.contains("judged control: published, 1 judgment(s)"), "{said}");
        let mut patch = proc::tool("patch");
        patch.args(["-s", "-p0", "-d"]).arg(tree.root.join("tree"));
        assert!(patch.arg("-i").arg(tree.root.join("2.patch")).status().unwrap().success());
        assert_eq!(tree.prints(), prints);
        let published = tree.texts();
        assert!(
            published[2].contains("namespace acme {\nstruct Options_legacy {"),
            "{published:?}"
        );

        // Run 3: a line of a rename has done its work, and what it named is in `acme` now.
        let (code, said) = tree.run(3, Some(&steps));
        assert_eq!(code, 3, "{said}");
        assert!(said.contains("is not applied: there is no `legacy::Options_legacy`"), "{said}");
        let (code, said) = tree.run(3, Some(STAY));
        assert_eq!(code, 0, "{said}");
        assert!(said.contains("judged control: nothing to publish, 1 judgment(s)"), "{said}");
        assert_eq!(tree.texts(), published);
    }
}

/// Lines of another tree publish nothing. A rename is checked first, and only a line
/// about an item says `stale`.
#[test]
fn wp961_the_steps_of_another_tree_publish_nothing() {
    let _judge = by_digest();
    let files = [
        ("ro/a.h", "#pragma once\nnamespace acme { inline int one() { return 1; } }\n"),
        (
            "src/m.cpp",
            "#include \"ro/a.h\"\nnamespace legacy { struct Thing { int v = 2; }; }\n\
             int main() { return legacy::Thing{}.v - 1 - acme::one(); }\n",
        ),
    ];
    let waive = format!("waive {} {} \"looked at\"\n", "a0".repeat(8), "b1".repeat(32));
    for compiler in gccs("the steps of another tree") {
        let tag = format!("wp961-stale-{}", compiler.name);
        let tree = Tree::new(test_root(&tag), &compiler, &files);
        for (steps, code, why) in [
            (format!("{RENAME}\n{STAY}\n"), 3, "is not applied: there is no `legacy::Options_l"),
            (waive.clone(), 3, "stale: the judge accepts every reader, so there is no such item"),
            (format!("{STAY}\n"), 1, "(fold_error)"),
        ] {
            let (ended, said) = tree.run(1, Some(&steps));
            assert_eq!(ended, code, "{steps}{said}");
            assert!(said.contains(why), "{steps}{said}");
            assert!(!tree.root.join("1.patch").exists(), "{steps}{said}");
        }
    }
}

/// `p18` of `docs/wp/WP-931.md`: from C++20 on a name before `<` may be a template that only an
/// argument finds. So nothing reports the bare call of a template that stays, in a class template
/// that no command instantiates, and an image with it could not be instantiated any more. The
/// call gets its path (`spec/landed/migrate/WP-973.md` §1). Only the comparison of the compiled
/// code lists the template; the digest finds the reader equal.
#[test]
fn wp961_a_call_in_a_template_that_nobody_instantiates_is_published() {
    let _judge = by_digest();
    let files = [
        (
            "ro/r.h",
            "#pragma once\nnamespace legacy { template <class A, class B> A conv(B b) { return A(b); } }\n",
        ),
        (
            "src/m.cpp",
            "#include \"ro/r.h\"\nnamespace legacy { int f() { return 3; }\n\
             template <class T> struct W { int g(T x) { return conv<int, T>(x); } }; }\n\
             int main() { return legacy::f() + legacy::conv<int, long>(4); }\n",
        ),
    ];
    for compiler in gccs("a template that nobody instantiates") {
        let tag = format!("wp961-template-{}", compiler.name);
        let tree = Tree::new(test_root(&tag), &compiler, &files);
        let unit = tree.root.join("tree/src/m.cpp");
        let instantiated = |namespace: &str| {
            let text = fs::read_to_string(&unit).unwrap();
            let file = tree.root.join("instantiated.cpp");
            fs::write(&file, format!("{text}template struct {namespace}::W<long>;\n")).unwrap();
            let mut build = (compiler.build)();
            build.arg(format!("-std={STANDARD}")).arg("-I").arg(tree.root.join("tree"));
            let out = build.arg("-c").arg(&file).arg("-o").arg(tree.root.join("w.o")).output();
            let out = out.unwrap();
            (out.status.success(), String::from_utf8_lossy(&out.stderr).into_owned())
        };
        let (compiles, said) = instantiated("legacy");
        assert!(compiles, "{said}");
        let (code, said) = tree.run(1, None);
        assert_eq!(code, 0, "{said}");
        assert!(said.contains("moved 2/2, declared stays 0, waived 0"), "{said}");
        assert!(said.contains("judged control: published, 1 judgment(s)"), "{said}");
        let digest = "waived 0; 1 reader(s) accepted on the front end's reading alone; the \
                      command's compiler was not asked; decided by the outcome digest: 1 equal, \
                      0 equal_in_core, 0 refused_over_records, 0 records_accept_digest_unknown\n";
        assert!(said.contains(digest), "{said}");
        let patch = fs::read_to_string(tree.root.join("1.patch")).unwrap();
        assert!(patch.contains("{ return ::legacy::conv<int, T>(x); }"), "{patch}");
        let mut patch = proc::tool("patch");
        patch.args(["-s", "-p0", "-d"]).arg(tree.root.join("tree"));
        assert!(patch.arg("-i").arg(tree.root.join("1.patch")).status().unwrap().success());
        let (compiles, said) = instantiated("acme");
        assert!(compiles, "{said}");
    }
}
