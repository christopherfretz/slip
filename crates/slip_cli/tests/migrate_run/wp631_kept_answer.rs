//! The answer for the pre-image that a store keeps (`spec/landed/exec/WP-631.md`)
//! is not read for another command or another move.

use super::*;

/// `u.cpp` starts `X<int>::m` in both images with `-DK`, and only after the
/// move without it.
const FLAG: Program = Program {
    header: concat!(
        next!("namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }\n"),
        "#ifdef K\ninline int k(){ return X<int>::m; }\n#endif\n"
    ),
    units: ONLY.units,
};

#[test]
fn a_kept_answer_is_not_read_for_another_command() {
    for standard in STANDARDS {
        let root = written("kept-command", FLAG, standard);
        let first = Ran::to("acme", root, FLAG, &[standard, "-DK"], &[]);
        first.assert_published("none");
        let second = Ran::to("acme", first.root, FLAG, &[standard], &[]);
        second.assert_refused(&["u.cpp: one_image_only"]);
        let third = Ran::to("acme", second.root, FLAG, &[standard, "-DK"], &[]);
        third.assert_published("none");
    }
}

/// `X<legacy::E>::m` is the only start of both images. A key of the pre-image
/// has the name after the move, so an answer for a move to `zeta` does not
/// have the variable of a move to `acme`.
#[test]
fn a_kept_answer_is_not_read_for_another_move() {
    const MOVED: Program = Program {
        header: next!("namespace legacy{ } namespace acme{ } namespace zeta{ }\n"),
        units: &[(
            "m.cpp",
            r#"#include "dep/d.h"
namespace legacy{ struct E:B{}; }
int main(){ return X<legacy::E>::m; }
"#,
        )],
    };
    for standard in STANDARDS {
        for (mode, options) in [("", &[][..]), ("-ladders", LADDERS)] {
            let mut root = written(&format!("kept-move{mode}"), MOVED, standard);
            for to in ["zeta", "acme", "zeta"] {
                let ran = Ran::to(to, root, MOVED, &[standard], options);
                ran.assert_published("none");
                assert_eq!(get_u64(ran.gate(), "parsed"), Some(1), "{to} {standard}");
                root = ran.root;
            }
        }
    }
}
