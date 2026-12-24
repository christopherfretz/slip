//! WP-623, `spec/verify.md` §5.5. `slip verify` compares every unit of a
//! tree, also one whose bytes are the same: a tree can change what a unit
//! reads without an edit of a file that it read. Nothing here is `unchanged`.
use super::built::{gcc, with_linker};
use super::*;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
/// A line that no digest decides.
const UNDECIDED: &str = "static_assert([] { return 4; }() == 4);\n";
const ONE: &str = "#pragma once\ninline int from() { return 1; }\n";
const TWO: &str = "#pragma once\ninline int from() { return 2; }\n";

struct Case {
    name: &'static str,
    /// The first line of `a.cpp`, whose `main` returns `from()`.
    include: &'static str,
    /// The options of its command, from the root of the tree.
    options: &'static [&'static str],
    /// The files and the symbolic links of the sources, and what the image
    /// has instead.
    before: &'static [(&'static str, &'static str)],
    after: &'static [(&'static str, &'static str)],
    links: [&'static [(&'static str, &'static str)]; 2],
    /// The exit code with an undecided line in `a.cpp`, and without: 1 is a
    /// mismatch, 4 an image that is not compared (1 in the closed world).
    exits: [i32; 2],
}

const CASES: [Case; 8] = [
    // The search looks in `one` first, and the image creates a file there.
    Case {
        name: "a created file wins an include",
        include: "#include \"h.h\"\n",
        options: &["-Ione", "-Itwo"],
        before: &[("two/h.h", ONE), ("one/other.h", "")],
        after: &[("one/h.h", TWO)],
        links: [&[], &[]],
        exits: [1, 1],
    },
    Case {
        name: "a created file is found by __has_include and read",
        include: "#if __has_include(\"one/h.h\")\n#include \"one/h.h\"\n#else\n\
                  #include \"two/h.h\"\n#endif\n",
        options: &[],
        before: &[("two/h.h", ONE), ("one/other.h", "")],
        after: &[("one/h.h", TWO)],
        links: [&[], &[]],
        exits: [1, 1],
    },
    Case {
        name: "the answer of __has_include turns",
        include: "#if __has_include(\"flag.h\")\nint from() { return 2; }\n#else\n\
                  int from() { return 1; }\n#endif\n",
        options: &[],
        before: &[],
        after: &[("flag.h", "")],
        links: [&[], &[]],
        exits: [1, 1],
    },
    Case {
        name: "the file is edited under another name",
        include: "#include \"link.h\"\n",
        options: &[],
        before: &[("h.h", ONE)],
        after: &[("h.h", TWO)],
        links: [&[("link.h", "h.h")], &[("link.h", "h.h")]],
        exits: [1, 1],
    },
    Case {
        name: "the file is edited under another path",
        include: "#include \"one/../h.h\"\n",
        options: &[],
        before: &[("h.h", ONE), ("one/other.h", "")],
        after: &[("h.h", TWO)],
        links: [&[], &[]],
        exits: [1, 1],
    },
    Case {
        name: "a link leads to another file",
        include: "#include \"link.h\"\n",
        options: &[],
        before: &[("one.h", ONE), ("two.h", TWO)],
        after: &[],
        links: [&[("link.h", "one.h")], &[("link.h", "two.h")]],
        exits: [4, 4],
    },
    Case {
        name: "the response file is edited",
        include: "int from() { return X; }\n",
        options: &["@x.rsp"],
        before: &[("x.rsp", "-DX=1\n")],
        after: &[("x.rsp", "-DX=2\n")],
        links: [&[], &[]],
        // The plan has the words of the sources' file for both sides.
        exits: [1, 0],
    },
    Case {
        name: "the file of .incbin is edited",
        include: "asm(\".data\\n.globl bytes\\nbytes: .incbin \\\"d.bin\\\"\\n.text\");\n\
                  extern \"C\" char bytes[];\nint from() { return bytes[0] - '0'; }\n",
        options: &[],
        before: &[("d.bin", "1")],
        after: &[("d.bin", "2")],
        links: [&[], &[]],
        exits: [1, 0],
    },
];

/// `a.cpp` is the same in both trees, and its value is not. KNOWN LIMIT: with
/// no undecided line, nothing shows an edited response file or an edited file
/// of `.incbin`, and the tree is verified.
#[test]
fn wp623_a_tree_that_changes_what_a_unit_reads_is_compared() {
    let gcc = gcc("the trees of WP-623");
    for (i, case) in CASES.iter().enumerate() {
        for standard in STANDARDS {
            let what = format!("{} at {standard}", case.name);
            let lines = [("undecided", UNDECIDED), ("decided", "")];
            for ((tag, line), exit) in lines.into_iter().zip(case.exits) {
                let f = Fixture::new(&format!("wp623-tree-{i}-{tag}-{standard}"));
                f.both(
                    "a.cpp",
                    &format!("{}{line}int main() {{ return from(); }}\n", case.include),
                );
                for (path, text) in case.before {
                    f.both(path, text);
                }
                for (path, text) in case.after {
                    f.write(&format!("post/{path}"), text);
                }
                for (tree, links) in ["s", "post"].into_iter().zip(case.links) {
                    for (name, to) in links {
                        std::os::unix::fs::symlink(to, f.path(&format!("{tree}/{name}"))).unwrap();
                    }
                }
                let dir = Fixture::text(&f.path("s"));
                let options = case.options.join(" ");
                f.write(
                    "cdb.json",
                    &format!(
                        "[{{\"directory\": \"{dir}\", \"file\": \"a.cpp\", \"command\": \
                         \"clang++ -std={standard} {options} -c a.cpp\"}}]"
                    ),
                );
                let (s, post) = (Fixture::text(&f.path("s")), Fixture::text(&f.path("post")));
                let closed = (f.parse(), if exit == 4 { 1 } else { exit });
                let open = (exit == 4).then(|| (f.parse_open(), exit));
                for (plan, code) in std::iter::once(closed).chain(open) {
                    let (out, report) = f.verify_report(&plan, &["--root", &s, "--post", &post]);
                    assert_eq!(u64_at(&report, "observers.unchanged"), 0, "{what}");
                    assert_eq!(out.code(), Some(code), "{what} {tag}: {out:?}");
                    let found = u64::from(exit == 1);
                    assert_eq!(u64_at(&report, "observers.mismatch"), found, "{what} {tag}");
                    let verdict = ["verified", "not verified", "incomplete"];
                    let verdict = verdict[[0, 1, 4].iter().position(|&c| c == code).unwrap()];
                    assert_eq!(out.value("verdict"), Some(verdict), "{what} {tag}");
                }
                // The line has no part in the value.
                if line.is_empty() {
                    continue;
                }

                for (tree, value) in [("s", 1), ("post", 2)] {
                    let gcc = gcc.as_ref().map(with_linker);
                    for mut compiler in std::iter::once(oracle::oracle().link()).chain(gcc) {
                        compiler.current_dir(f.path(tree)).arg(format!("-std={standard}"));
                        compiler.args(["-w"]).args(case.options).args(["a.cpp", "-o"]);
                        let out = compiler.arg(f.path("prog")).output().unwrap();
                        let err = String::from_utf8_lossy(&out.stderr);
                        assert!(out.status.success(), "{what}: {err}");
                        let code = proc::program(f.path("prog")).status().unwrap().code();
                        assert_eq!(code, Some(value), "{what}: {tree}");
                    }
                }
            }
        }
    }
}

/// The sources are the same, and the module file that `a.cpp` imports is
/// another one. Slip records only the sources that a module file was made
/// from. A module is C++20.
#[test]
fn wp623_a_tree_with_another_module_file_is_compared() {
    let interface = "export module M;\nexport inline int from() { return V; }\n";
    for standard in ["c++20", "c++23"] {
        let f = Fixture::new(&format!("wp623-module-{standard}"));
        f.both("m.cppm", interface);
        f.both("a.cpp", "import M;\nint a() { return from(); }\n");
        for (tree, value) in [("s", "-DV=1"), ("post", "-DV=2")] {
            let tree = f.path(tree);
            let [from, to] =
                [tree.join("m.cppm"), tree.join("M.pcm")].map(|p| p.display().to_string());
            let option = format!("-std={standard}");
            let args = [&*option, value, "-fclang-compat=19", "--precompile", &*from, "-o", &*to];
            slip_kiln::tree::run_kiln(&args).expect("the module file");
        }
        let dir = Fixture::text(&f.path("s"));
        let compiler = oracle::oracle().as_command_word().display();
        f.write(
            "cdb.json",
            &format!(
                "[{{\"directory\": \"{dir}\", \"file\": \"a.cpp\", \"command\": \
                 \"{compiler} -std={standard} -fmodule-file=M=M.pcm -c a.cpp\"}}]"
            ),
        );
        let plan = f.parse();
        let (s, post) = (Fixture::text(&f.path("s")), Fixture::text(&f.path("post")));
        let (out, report) = f.verify_report(&plan, &["--root", &s, "--post", &post]);
        assert_eq!(out.code(), Some(1), "{standard}: {out:?}");
        assert_eq!(u64_at(&report, "observers.mismatch"), 1, "{standard}");
        assert_eq!(u64_at(&report, "observers.unchanged"), 0, "{standard}");
    }
}
