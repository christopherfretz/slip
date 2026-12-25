//! Probe: a computed include that brings in the same file before and after the
//! run's own edit, found by another search directory or spelling. What that
//! file includes in its turn, or `__builtin_FILE()` in it, is not the same.
use super::*;

const HEAD: &str = "#pragma once\n#define DEP_S2(x) #x\n#define DEP_S(x) DEP_S2(x)\n";
const LINE: &str = "#ifdef DEP_L\n#line 90\n#else\n#line 7\n#endif\n\
                    namespace dep {\ninline int l(int v = __builtin_LINE()) { return v; }\n\
                    inline int z() { return l() > 80 ? 90 : 1; }\n}\n";
const FILE: &str = "namespace dep { inline int l(const char* f = __builtin_FILE()) {\n\
                    return __builtin_strstr(f, \"legacy\") ? 1 : 90; } }\n";

fn split(dep: &str) -> Program<'static> {
    let mut program = library("")
        .with(
            "code/m.cpp",
            "#include \"own/own.h\"\n#include \"own/hook.h\"\nint b();\n\
             inline int w() { return OWN_NS(2); }\n\
             int main() { return legacy::size(1) + b(); }\n",
        )
        .with("code/own/hook.h", "#pragma once\n#define OWN_NS legacy::size\n")
        .with(
            "code/b.cpp",
            "#include \"own/hook.h\"\n#include \"dep/dep.h\"\nint b() { return dep::z(); }\n",
        )
        .with("dep/dep.h", &format!("{HEAD}{dep}"))
        .with("dep/dep.cpp", "int dep_unit() { return 0; }\n");
    program.library = Some(&[]);
    program.more = &["code/b.cpp"];
    program
}

fn keeps_the_value(name: &str, program: &Program) {
    program.every(name, &[], |what, did| {
        assert!(did.before.iter().all(|&v| v == 5), "{what}: {:?}", did.before);
        if let Some(after) = &did.after {
            assert!(after.iter().all(|&v| v == 5), "{what}: {after:?}\n{}", did.text);
        }
    });
}

/// `dep/i/k.h` is found through the first directory before and through the
/// second after, and its `#include_next` goes on from there.
#[test]
fn zz_the_same_file_from_another_search_directory() {
    let mut program = split(&format!("#include DEP_S(OWN_NS/../../k.h)\n{LINE}"))
        .with("dep/i/k.h", "#include_next <DEP_part.h>\n")
        .with("dep/i/a/legacy::size/p.h", "")
        .with("dep/i/b/::acme::size/p.h", "")
        .with("dep/i/b/DEP_part.h", "")
        .with("dep/i/c/DEP_part.h", "#define DEP_L\n");
    program.flags = [&["-I@/dep/i/a", "-I@/dep/i/b", "-I@/dep/i/c"], &[]];
    keeps_the_value("zz-next", &program);
}

/// `dep/k.h` is the same file by two spellings, and says its own.
#[test]
fn zz_the_same_file_by_another_spelling() {
    let program = split(&format!("{FILE}#include DEP_S(dep/OWN_NS/../k.h)\n"))
        .with("dep/k.h", "namespace dep { inline int z() { return l(); } }\n")
        .with("dep/legacy::size/p.h", "")
        .with("dep/::acme::size/p.h", "");
    keeps_the_value("zz-spelling", &program);
}
