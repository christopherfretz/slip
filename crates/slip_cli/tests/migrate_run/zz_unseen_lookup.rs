//! `--hold-unseen-rows` and a row that differs only in its lookup sets
//! (WP-875): the differing lookup is in code that no command compiles, beside
//! another lookup in code that the command does compile.

use super::equal_undecided::{Case, compilers, left_out};
use super::*;

#[test]
fn a_differing_lookup_that_no_command_compiles_holds_its_row() {
    let w = "#pragma once\nnamespace acme {\nstruct OS { };\n\
             template <class T> int emit(T, long) { return 1; }\n\
             template <class T> int helper(T) { return 4; }\n}\n";
    let t = "#pragma once\n#include \"dep/w.h\"\nnamespace acme {\n\
             template <class T> int f(T t, int n = emit(T(), 0)) { return n * 10 + helper(t); }\n}\n";
    let own = "#pragma once\n#include \"dep/w.h\"\nnamespace legacy {\nint emit(acme::OS, int);\n}\n";
    let main = "#include \"own.h\"\n#include \"dep/t.h\"\n\
                int legacy::emit(acme::OS, int) { return 2; }\n\
                template int acme::f<int>(int, int);\n\
                int main() { return acme::f(3, 0); }\n";
    let files = [("dep/w.h", w), ("dep/t.h", t), ("own.h", own), ("m.cpp", main)];
    for compiler in compilers() {
        let case = Case::with_policy("unseen-lookup", "", &files);
        let ran = case.run(
            &compiler,
            "c++17",
            &["--judged-control", "--closed-world", "--hold-unseen-rows"],
        );
        left_out(&ran, "--hold-unseen-rows: 1 row(s) that differ are not wholly in code");
    }
}
