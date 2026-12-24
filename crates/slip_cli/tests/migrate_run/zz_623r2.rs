//! Probe programs for the rule of the reader that no edit reaches.
use super::*;

/// Prints how the control ends and what both trees return.
fn show(name: &str, standard: &str, program: Program<'_>, link: &[&str]) {
    let root = test_root(&format!("zz623-{name}-{standard}"));
    show_in(root, name, standard, program, link);
}

fn show_in(root: case_scratch::Scratch, name: &str, standard: &str, program: Program<'_>, link: &[&str]) {
    let options = ["--judged-control", "--closed-world"];
    let summary = run_program(&root, standard, program, &options);
    let run = Judged { root, summary, standard, program };
    let control = report(&run.summary).get("judged_control").cloned();
    let unchanged = control.as_ref().and_then(|c| c.get("unchanged")).cloned();
    let over: Vec<_> = control
        .as_ref()
        .and_then(|c| c.get("overruled"))
        .and_then(Value::as_array)
        .map(|a| a.iter().map(|r| main_name(r).to_owned()).collect())
        .unwrap_or_default();
    let patch = fs::read_to_string(run.root.join("final.patch")).unwrap_or_default();
    let mut values = vec![];
    if rows(report(&run.summary), "blame").last().is_some_and(|l| get_str(l, "overlay").is_some()) {
        run.post();
        run.linked(link, true, |tree, code| {
            values.push(format!("{tree}={}", code.map_or_else(|e| format!("LINKERR {}", e.lines().next().unwrap_or("")), |c| c.to_string())));
        });
    }
    println!(
        "ZZ {name} {standard} stop={} unchanged={unchanged:?} overruled={over:?} patch={} {values:?}",
        run.stop(),
        patch.len()
    );
    if std::env::var_os("ZZ_CONTROL").is_some() {
        println!("   {control:?}");
    }
}

const LABEL: &str = "__attribute__((weak)) int alias() __asm__(\"_ZN6legacy5movedEv\");\n";

#[test]
fn zz_forms() {
    let ext_c = "extern \"C\" __attribute__((weak)) int _ZN6legacy5movedEv();\n\
        int f_x() { return _ZN6legacy5movedEv ? 1 : 0; }\n";
    let redirect = "#include <sys/cdefs.h>\nextern \"C\" __attribute__((weak)) int __REDIRECT(alias, (void), _ZN6legacy5movedEv);\n\
        int f_x() { return alias ? 1 : 0; }\n";
    let sysmacro = "#include <mac.h>\n__attribute__((weak)) int alias() LAB;\nint f_x() { return alias ? 1 : 0; }\n";
    let sysmacro_decl = "#include <mac.h>\nDECL\nint f_x() { return alias ? 1 : 0; }\n";
    let sysasm = "#include <mac.h>\nASM\nextern \"C\" long in_asm;\nint f_x() { return in_asm ? 1 : 0; }\n";
    let pragma_before = "#pragma redefine_extname alias _ZN6legacy5movedEv\n#include <decl.h>\n\
        int f_x() { return alias ? 1 : 0; }\n";
    let pragma_after = "#include <decl.h>\n#pragma redefine_extname alias _ZN6legacy5movedEv\n\
        int f_x() { return alias ? 1 : 0; }\n";
    let marker = "# 1 \"q.h\" 1 3\n__attribute__((weak)) int alias() __asm__(\"_ZN6legacy5movedEv\");\n# 4 \"b.cpp\" 2\n\
        int f_x() { return alias ? 1 : 0; }\n";
    let uninst = "template <class T> int t() { __attribute__((weak)) extern int alias() __asm__(\"_ZN6legacy5movedEv\"); return alias ? 1 : 0; }\n\
        int f_x() { return t<int>(); }\n";
    let lambda_label = "int f_x() { return [] { __attribute__((weak)) extern int alias() __asm__(\"_ZN6legacy5movedEv\"); return alias ? 1 : 0; }(); }\n";
    let variable = "extern \"C\" __attribute__((weak)) char v __asm__(\"_ZN6legacy5movedEv\");\nint f_x() { return &v ? 1 : 0; }\n";
    let block = "namespace legacy { inline int peek() { __attribute__((weak)) int moved(); return moved ? 1 : 0; } }\n\
        int f_x() { return legacy::peek(); }\n";
    let block_closure = "namespace legacy { template <class T> int peek(T) { enum { v = [] { return 7; }() };\n\
        return [] { __attribute__((weak)) extern int moved(); return moved ? 1 : 0; }(); } }\n\
        int f_x() { return legacy::peek(0); }\n";
    let block_closure2 = "namespace legacy { inline int peek() { enum { v = [] { return 7; }() };\n\
        struct L { static int go() { __attribute__((weak)) extern int moved(); return moved ? 1 : 0; } }; return L::go(); } }\n\
        int f_x() { return legacy::peek(); }\n";
    let block_uneval = "namespace legacy { template <class T> int peek(T) { decltype([] { __attribute__((weak)) extern int moved(); return moved ? 1 : 0; }) l; return l(); } }\n\
        int f_x() { return legacy::peek(0); }\n";
    let embed = "const char e[] = {\n#embed \"h.h\"\n};\nint f_x() { for (char c : e) if (c == 'l') return 1; return 0; }\n";
    let imacros = "int f_x() { return K(1) ? 1 : 0; }\n";
    let programs: Vec<(&str, &[&str], &str)> = vec![
        ("ext_c", &[], ext_c),
        ("redirect", &[], redirect),
        ("sysmacro", &["-isystem", "{dir}/dep"], sysmacro),
        ("sysmacro_decl", &["-isystem", "{dir}/dep"], sysmacro_decl),
        ("sysasm", &["-isystem", "{dir}/dep"], sysasm),
        ("pragma_before", &["-isystem", "{dir}/dep"], pragma_before),
        ("pragma_after", &["-isystem", "{dir}/dep"], pragma_after),
        ("marker", &[], marker),
        ("uninst", &[], uninst),
        ("lambda_label", &[], lambda_label),
        ("variable", &[], variable),
        ("block", &[], block),
        ("block_closure", &[], block_closure),
        ("block_closure2", &[], block_closure2),
        ("block_uneval", &[], block_uneval),
        ("embed", &["-w"], embed),
        ("imacros", &["-imacros", "{dir}/mm.h"], imacros),
        ("cmdline", &["-DLAB=__asm__(\\\"_ZN6legacy5movedEv\\\")"], "__attribute__((weak)) int alias() LAB;\nint f_x() { return alias ? 1 : 0; }\n"),
    ];
    let mac = "#define LAB __asm__(\"_ZN6legacy5movedEv\")\n#define DECL __attribute__((weak)) int alias() __asm__(\"_ZN6legacy5movedEv\");\n\
        #define ASM asm(\".weak _ZN6legacy5movedEv\\n.data\\n.globl in_asm\\nin_asm: .quad _ZN6legacy5movedEv\\n.text\");\n";
    let decl = "extern \"C\" __attribute__((weak)) int alias();\n";
    let only = std::env::var("ZZ_ONLY").unwrap_or_default();
    for (name, flags, text) in programs {
        if !only.is_empty() && !only.split(',').any(|o| o == name) {
            continue;
        }
        for (tag, line) in [("u", UNDECIDED), ("d", "")] {
            let main = format!("{MOVED}int f_x();\nint main() {{ return legacy::zero() + f_x(); }}\n");
            // `# 1` needs its own line; the undecided line stays first.
            let b = format!("{line}{text}");
            let files = [
                ("m.cpp", &main[..]),
                ("h.h", MOVED_H),
                ("mm.h", "#define K(x) (sizeof(#x) == 2)\n"),
                ("b.cpp", &b),
                ("dep/mac.h", mac),
                ("dep/decl.h", decl),
            ];
            let flags = [("b.cpp", flags)];
            let program = Program { files: &files, flags: &flags, ..Program::default() };
            for standard in ["c++17", "c++20"] {
                if name == "block_uneval" && standard == "c++17" {
                    continue;
                }
                let (n, p) = (format!("{name}-{tag}"), program);
                let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| show(&n, standard, p, &[])));
                if done.is_err() {
                    println!("ZZ {n} {standard} PANIC");
                }
            }
        }
    }
}

/// The label is in a module, whose sources nobody edits, or in a precompiled
/// header.
#[test]
fn zz_module() {
    let label = format!("module;\n{LABEL}export module M;\nexport inline int from() {{ return alias ? 1 : 0; }}\n");
    let purview = format!("export module M;\nextern \"C++\" {{ {LABEL} }}\nexport inline int from() {{ return alias ? 1 : 0; }}\n");
    let asm = "export module M;\nexport extern \"C\" inline int from() { long v; __asm__(\".weak _ZN6legacy5movedEv\\n movq _ZN6legacy5movedEv@GOTPCREL(%%rip), %0\" : \"=r\"(v)); return v ? 1 : 0; }\n";
    let main = format!("{MOVED}int f_x();\nint main() {{ return legacy::zero() + f_x(); }}\n");
    for (tag, interface) in [("label", &label[..]), ("purview", &purview), ("asm", asm)] {
        for (t, line) in [("u", UNDECIDED), ("d", "")] {
            for standard in ["c++20", "c++23"] {
                let b = format!("import M;\n{line}int f_x() {{ return from(); }}\n");
                let files = [("m.cpp", &main[..]), ("h.h", MOVED_H), ("dep/m.cppm", interface), ("b.cpp", &b)];
                let name = format!("module-{tag}-{t}");
                let root = test_root(&format!("zz623-{name}-{standard}"));
                let src = root.join("src");
                fs::create_dir_all(src.join("dep")).unwrap();
                for (n, text) in files {
                    fs::write(src.join(n), text).unwrap();
                }
                let [from, to, cl] = [src.join("dep/m.cppm"), root.join("M.pcm"), root.join("C.pcm")].map(|p| p.display().to_string());
                let option = format!("-std={standard}");
                let args = [&*option, "-fclang-compat=19", "--precompile", &*from, "-o", &*to];
                if let Err(e) = slip_kiln::tree::run_kiln(&args) {
                    println!("ZZ {name} no module: {e:?}");
                    continue;
                }
                let _ = cl;
                let flags: [(&str, &[&str]); 1] = [("b.cpp", &["-fmodule-file=M={dir}/../M.pcm"])];
                let program = Program { files: &files, flags: &flags, ..Program::default() };
                let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let options = ["--judged-control", "--closed-world"];
                    let summary = run_program(&root, standard, program, &options);
                    let control = report(&summary).get("judged_control").cloned().unwrap();
                    let over = control.get("overruled").and_then(Value::as_array).map(|a| a.iter().map(|r| main_name(r).to_owned()).collect::<Vec<_>>());
                    println!("ZZ {name} {standard} stop={:?} unchanged={:?} over={over:?}", get_str(&summary, "stop_reason"), control.get("unchanged"));
                    if std::env::var_os("ZZ_CONTROL").is_some() {
                        println!("   {control:?}");
                    }
                }));
                if done.is_err() {
                    println!("ZZ {name} {standard} PANIC");
                }
            }
        }
    }
}

/// A configuration file of the driver, and a precompiled header.
#[test]
fn zz_command() {
    let main = "namespace legacy { inline int f() { return 7; } }
struct S { S &operator-(int) { return *this; } S &operator=(int) { return *this; } };
int DLEG;
int f_x();
int main() { S s; int DLEG = 0;
(s
#include \"x.cfg\"
);
return f_x(); }
";
    let b = format!("{UNDECIDED}#define T(x) #x\n#define V(x) T(x)\nint f_x() {{ return V(LEG)[0] == 'l' ? 1 : 0; }}\n");
    for (name, flag) in [
        ("config-eq", &["--config={dir}/x.cfg"][..]),
        ("config", &["--config", "{dir}/x.cfg"]),
        ("rsp-comment", &["@x.cfg"]),
        ("rsp-dir", &["@./dep/../x.cfg"]),
    ] {
        let files = [("m.cpp", main), ("x.cfg", "-DLEG=legacy::f()\n"), ("b.cpp", &b), ("dep/z.h", "")];
        let flags = [("b.cpp", flag)];
        let program = Program { files: &files, flags: &flags, ..Program::default() };
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| show(name, "c++17", program, &[])));
        if done.is_err() {
            println!("ZZ {name} PANIC");
        }
    }
}

/// A read-only reader that declares what moves, in places that no digest
/// decides. `m.cpp` defines it.
#[test]
fn zz_readonly() {
    let body = "__attribute__((weak)) extern int moved(); return moved ? 1 : 0;";
    let block = format!("namespace legacy {{ inline int peek() {{ {body} }} }}\nint f_x() {{ return legacy::peek(); }}\n");
    let template = format!("namespace legacy {{ template <class T> int peek(T) {{ {body} }} }}\nint f_x() {{ return legacy::peek(0); }}\n");
    let enumerator = format!("namespace legacy {{ template <class T> int peek(T) {{ enum {{ v = [] {{ return 7; }}() }}; return [] {{ {body} }}(); }} }}\nint f_x() {{ return legacy::peek(0); }}\n");
    let uneval = format!("namespace legacy {{ template <class T> int peek(T) {{ decltype([] {{ {body} }}) l; return l(); }} }}\nint f_x() {{ return legacy::peek(0); }}\n");
    let uneval_plain = format!("namespace legacy {{ inline int peek() {{ decltype([] {{ {body} }}) l; return l(); }} }}\nint f_x() {{ return legacy::peek(); }}\n");
    let uneval_ns = format!("namespace legacy {{ using L = decltype([] {{ {body} }}); inline int peek() {{ return L{{}}(); }} }}\nint f_x() {{ return legacy::peek(); }}\n");
    let friend = "namespace legacy { template <class T> struct F { __attribute__((weak)) friend int moved(); static int go() { return moved ? 1 : 0; } }; }\nint f_x() { return 0; }\n".to_owned();
    let tag_only = "namespace legacy { struct Tag; }\ntemplate <class T> struct R { static int id; };\nint f_x() { extern int unused; return [] { decltype([] { return sizeof(R<legacy::Tag> *); }) l; return l() ? 0 : 1; }(); }\n".to_owned();
    let main = format!("{MOVED}int f_x();\nint main() {{ return legacy::zero() + f_x(); }}\n");
    for (name, text) in [("block", block), ("template", template), ("enumerator", enumerator), ("uneval", uneval), ("uneval_plain", uneval_plain), ("uneval_ns", uneval_ns), ("friend", friend), ("tag_only", tag_only)] {
        for (t, line) in [("u", UNDECIDED), ("d", "")] {
            let b = format!("{line}{text}");
            let files = [("m.cpp", &main[..]), ("h.h", MOVED_H), ("dep/b.cpp", &b)];
            let program = Program { files: &files, ..Program::default() };
            let n = format!("ro-{name}-{t}");
            let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| show(&n, "c++20", program, &[])));
            if done.is_err() {
                println!("ZZ {n} PANIC");
            }
        }
    }
}

/// `c.cpp` reads a header that the run edits, through a mechanism besides
/// `#include`.
#[test]
fn zz_reads() {
    let main = format!("{MOVED}int f_x();\nint main() {{ return legacy::zero() + f_x(); }}\n");
    let embed = "const unsigned char e[] = {\n#embed \"h.h\"\n};\nint f_x() { for (int c : e) if (c == 'l') return 1; return 0; }\n";
    let embed_link = "const unsigned char e[] = {\n#embed \"dep/l.h\"\n};\nint f_x() { for (int c : e) if (c == 'l') return 1; return 0; }\n";
    let forced = "int f_x() { return 0; }\n";
    for (name, flags, text) in [
        ("embed", &["-Wno-c23-extensions"][..], embed),
        ("embed-link", &["-Wno-c23-extensions"], embed_link),
        ("forced", &["-include", "{dir}/h.h"], forced),
        ("imacros", &["-imacros", "{dir}/h.h"], forced),
    ] {
        let b = format!("{UNDECIDED}{text}");
        let files = [("m.cpp", &main[..]), ("h.h", MOVED_H), ("b.cpp", &b)];
        let flags = [("b.cpp", flags)];
        let program = Program { files: &files, flags: &flags, links: &[], units: &[] };
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let root = test_root(&format!("zz623-reads-{name}"));
            if name == "embed-link" {
                fs::create_dir_all(root.join("src/dep")).unwrap();
                std::os::unix::fs::symlink("../h.h", root.join("src/dep/l.h")).unwrap();
            }
            let options = ["--judged-control", "--closed-world"];
            let summary = run_program(&root, "c++20", program, &options);
            let control = report(&summary).get("judged_control").cloned().unwrap();
            println!("ZZ reads-{name} stop={:?} unchanged={:?} {:?}", get_str(&summary, "stop_reason"), control.get("unchanged"), control.get("unpublished").map(|u| rows(u, "readers").iter().map(|r| main_name(r).to_owned()).collect::<Vec<_>>()));
        }));
        if done.is_err() {
            println!("ZZ reads-{name} PANIC");
        }
    }
}

/// A read-only reader declares the name that the move gives: before it the
/// weak name is null, after it the program defines it.
#[test]
fn zz_destination() {
    let body = "__attribute__((weak)) extern int moved(); return moved ? 1 : 0;";
    let plain = "namespace acme { __attribute__((weak)) int moved(); }\nint f_x() { return acme::moved ? 1 : 0; }\n".to_owned();
    let block = format!("namespace acme {{ inline int peek() {{ {body} }} }}\nint f_x() {{ return acme::peek(); }}\n");
    let enumerator = format!("namespace acme {{ template <class T> int peek(T) {{ enum {{ v = [] {{ return 7; }}() }}; return [] {{ {body} }}(); }} }}\nint f_x() {{ return acme::peek(0); }}\n");
    let uneval = format!("namespace acme {{ template <class T> int peek(T) {{ decltype([] {{ {body} }}) l; return l(); }} }}\nint f_x() {{ return acme::peek(0); }}\n");
    let uneval_plain = format!("namespace acme {{ inline int peek() {{ decltype([] {{ {body} }}) l; return l(); }} }}\nint f_x() {{ return acme::peek(); }}\n");
    let uneval_ns = format!("namespace acme {{ using L = decltype([] {{ {body} }}); inline int peek() {{ return L{{}}(); }} }}\nint f_x() {{ return acme::peek(); }}\n");
    let ext_c = "extern \"C\" __attribute__((weak)) int _ZN4acme5movedEv();\nint f_x() { return _ZN4acme5movedEv ? 1 : 0; }\n".to_owned();
    let main = format!("{MOVED}int f_x();\nint main() {{ return legacy::zero() + f_x(); }}\n");
    for (name, text) in [("plain", plain), ("block", block), ("enumerator", enumerator), ("uneval", uneval), ("uneval_plain", uneval_plain), ("uneval_ns", uneval_ns), ("ext_c", ext_c)] {
        for (t, line) in [("u", UNDECIDED), ("d", "")] {
            for dir in ["dep/b.cpp", "b.cpp"] {
                let b = format!("{line}{text}");
                let files = [("m.cpp", &main[..]), ("h.h", MOVED_H), (dir, &b)];
                let program = Program { files: &files, ..Program::default() };
                let n = format!("dest-{}-{name}-{t}", dir.len());
                let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| show(&n, "c++20", program, &[])));
                if done.is_err() {
                    println!("ZZ {n} PANIC");
                }
            }
        }
    }
}

/// A precompiled header made from a header that the run edits.
#[test]
fn zz_pch() {
    let main = format!("{MOVED}int f_x();\nint main() {{ return legacy::zero() + f_x(); }}\n");
    let b = format!("{UNDECIDED}int f_x() {{ return 0; }}\n");
    let files = [("m.cpp", &main[..]), ("h.h", MOVED_H), ("b.cpp", &b)];
    let root = test_root("zz623-pch");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    for (n, text) in files {
        fs::write(src.join(n), text).unwrap();
    }
    let [from, to] = [src.join("h.h"), root.join("P.pch")].map(|p| p.display().to_string());
    let args = ["-std=c++20", "-fclang-compat=19", "-x", "c++-header", &*from, "-o", &*to];
    if let Err(e) = slip_kiln::tree::run_kiln(&args) {
        println!("ZZ pch not made: {e:?}");
        return;
    }
    let flags: [(&str, &[&str]); 1] = [("b.cpp", &["-include-pch", "{dir}/../P.pch"])];
    let program = Program { files: &files, flags: &flags, ..Program::default() };
    let options = ["--judged-control", "--closed-world"];
    let summary = run_program(&root, "c++20", program, &options);
    let control = report(&summary).get("judged_control").cloned().unwrap();
    println!("ZZ pch stop={:?} unchanged={:?} {control:?}", get_str(&summary, "stop_reason"), control.get("unchanged"));
}

/// Two entries of the database have the same words, the second from a response
/// file that the run edits.
#[test]
fn zz_two_entries() {
    let main = "namespace legacy { inline int f() { return 7; } }
struct S { S &operator-(int) { return *this; } S &operator=(int) { return *this; } };
int DLEG;
int f_x();
int main() { S s; int DLEG = 0;
(s
#include \"x.rsp\"
);
return f_x(); }
";
    let b = format!("{UNDECIDED}#define T(x) #x\n#define V(x) T(x)\nint f_x() {{ return V(LEG)[0] == 'l' ? 1 : 0; }}\n");
    for second in [false, true] {
        for standard in ALL {
            let root = test_root(&format!("zz623-entries-{second}-{standard}"));
            let extra = [("x.rsp", "-DLEG=legacy::f()\n"), ("b.cpp", &b[..])];
            let options = ["--judged-control", "--closed-world"];
            let summary = run_fixture(&root, "40", main, "", &extra, (&options, standard), |cdb| {
                let text = fs::read_to_string(cdb).unwrap();
                let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
                let at = lines.iter().position(|l| l.contains("/b.cpp\"")).unwrap();
                let comma = lines[at].ends_with(',');
                let line = lines[at].trim_end_matches(',').to_owned();
                let with = |word: &str| line.replace("\"-c\"", &format!("\"{word}\", \"-c\""));
                let src = root.join("src");
                let own = with("-DLEG=legacy::f()");
                let named = with(&format!("@{}/x.rsp", src.display()));
                let pair = if second { [own, named] } else { [own.clone(), own] };
                lines[at] = format!("{},\n{}{}", pair[0], pair[1], if comma { "," } else { "" });
                fs::write(cdb, lines.join("\n")).unwrap();
            });
            let control = report(&summary).get("judged_control").cloned().unwrap();
            let edited = fs::read_to_string(root.join("final.patch")).unwrap_or_default().contains("x.rsp");
            println!("ZZ entries second={second} {standard} stop={:?} unchanged={:?} edits-rsp={edited}", get_str(&summary, "stop_reason"), control.get("unchanged"));
        }
    }
}
