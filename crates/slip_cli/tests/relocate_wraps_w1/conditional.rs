//! Whole-chain cuts, refused splits and alternate configurations (WP-436).

use super::{Views, case, causes, clang_check, rule, run_checked};

const STAY: &str = "stay legacy::s\n";
const EMPTY: &[&str] = &[];
const ALT: &[&str] = &["-DALT"];
const FIRST: &[&str] = &["-DFIRST"];
const MIDDLE: &[&str] = &["-DMIDDLE"];
const FIRST_AND_LAST: Views<'_> = &[("a.cpp", FIRST), ("a.cpp", EMPTY)];
const ALL_THREE: Views<'_> = &[("a.cpp", FIRST), ("a.cpp", MIDDLE), ("a.cpp", EMPTY)];
const READ_ONE: Views<'_> = &[("a.cpp", EMPTY)];
const THREE_ARMS: &str = "\
namespace legacy {
int lead() { return 0; }
#if defined(FIRST)
int s() { return 1; }
#elif defined(MIDDLE)
int s() { return 2; }
#else
int s() { return 3; }
#endif
int tail() { return 4; }
}
int use() { return legacy::lead() + legacy::s() + legacy::tail(); }
";
const SCOPE_CHANGING_ARM: &str = "\
namespace legacy {
int lead() { return 0; }
#ifndef ALT
int s() { return 1; }
#else
int s() { return 2; }
namespace shifted {
#endif
int tail() { return 3; }
#ifdef ALT
}
#endif
}
";
struct Example {
    name: &'static str,
    source: &'static str,
    policy: &'static str,
    views: Views<'static>,
    post: &'static str,
    rounds: usize,
    refusals: &'static [&'static str],
    causes: &'static [&'static str],
    extra: &'static [(&'static [&'static str], &'static str)],
}
const EXAMPLES: [Example; 7] = [
    // These seven independent openings share the same two configurations.
    Example {
        name: "unread-between-stayers-beside-mover-twins-and-braces",
        source: "\
namespace legacy {
int if_only_s() { return 1; }
#ifdef ALT
int if_only_hidden() { return 2; }
#endif
int if_only_t() { return 3; }
int if_only_m() { return 4; }
}
#ifdef ALT
int if_only_use() { return legacy::if_only_hidden(); }
#endif

namespace legacy {
int else_only_s() { return 1; }
#ifndef ALT
#else
int else_only_hidden() { return 2; }
#endif
int else_only_t() { return 3; }
int else_only_m() { return 4; }
}
#ifdef ALT
int else_only_use() { return legacy::else_only_hidden(); }
#endif

namespace legacy {
int next_to_mover_s() { return 1; }
#ifdef ALT
int next_to_mover_hidden() { return 2; }
#endif
int next_to_mover_m() { return 3; }
}

namespace legacy {
int held_twin_s() { return 0; }
#ifndef ALT
int held_twin_twin() { return 1; }
#else
int held_twin_twin() { return 2; }
#endif
int held_twin_t() { return 3; }
int held_twin_m() { return 4; }
}
int held_twin_use() { return legacy::held_twin_twin(); }

namespace legacy {
int lone_twin_lead() { return 0; }
#ifdef ALT
int lone_twin_s() { return 1; }
#else
int lone_twin_s() { return 2; }
#endif
int lone_twin_tail() { return 3; }
}
int lone_twin_use() { return legacy::lone_twin_s(); }

namespace legacy {
#ifdef ALT
int at_edge_s() { return 1; }
#else
int at_edge_s() { return 2; }
#endif
int at_edge_m() { return 3; }
}
namespace legacy {
int at_edge_n() { return 4; }
#ifndef ALT
int at_edge_t() { return 5; }
#else
int at_edge_t() { return 6; }
#endif
}

namespace legacy {
int moving_twin_s() { return 0; }
#ifdef ALT
int moving_twin_m() { return 1; }
#else
int moving_twin_m() { return 2; }
#endif
int moving_twin_t() { return 3; }
}
int moving_twin_use() { return legacy::moving_twin_m(); }
",
        post: "\
namespace acme {
} namespace legacy { int if_only_s() { return 1; }
#ifdef ALT
int if_only_hidden() { return 2; }
#endif
int if_only_t() { return 3; } } namespace acme {
int if_only_m() { return 4; }
}
#ifdef ALT
int if_only_use() { return legacy::if_only_hidden(); }
#endif

namespace acme {
} namespace legacy { int else_only_s() { return 1; }
#ifndef ALT
#else
int else_only_hidden() { return 2; }
#endif
int else_only_t() { return 3; } } namespace acme {
int else_only_m() { return 4; }
}
#ifdef ALT
int else_only_use() { return legacy::else_only_hidden(); }
#endif

namespace acme {
} namespace legacy { int next_to_mover_s() { return 1; } } namespace acme {
#ifdef ALT
int next_to_mover_hidden() { return 2; }
#endif
int next_to_mover_m() { return 3; }
}

namespace acme {
} namespace legacy { int held_twin_s() { return 0; }
#ifndef ALT
int held_twin_twin() { return 1; }
#else
int held_twin_twin() { return 2; }
#endif
int held_twin_t() { return 3; } } namespace acme {
int held_twin_m() { return 4; }
}
int held_twin_use() { return legacy::held_twin_twin(); }

namespace acme {
int lone_twin_lead() { return 0; } } namespace legacy {
#ifdef ALT
int lone_twin_s() { return 1; }
#else
int lone_twin_s() { return 2; }
#endif
} namespace acme { int lone_twin_tail() { return 3; }
}
int lone_twin_use() { return legacy::lone_twin_s(); }

namespace acme { } namespace legacy {
#ifdef ALT
int at_edge_s() { return 1; }
#else
int at_edge_s() { return 2; }
#endif
} namespace acme { int at_edge_m() { return 3; }
}
namespace acme {
int at_edge_n() { return 4; } } namespace legacy {
#ifndef ALT
int at_edge_t() { return 5; }
#else
int at_edge_t() { return 6; }
#endif
} namespace acme { }

namespace acme {
} namespace legacy { int moving_twin_s() { return 0; } } namespace acme {
#ifdef ALT
int moving_twin_m() { return 1; }
#else
int moving_twin_m() { return 2; }
#endif
} namespace legacy { int moving_twin_t() { return 3; } } namespace acme {
}
int moving_twin_use() { return acme::moving_twin_m(); }
",
        policy: "\
stay legacy::if_only_s
stay legacy::if_only_t
stay legacy::else_only_s
stay legacy::else_only_t
stay legacy::next_to_mover_s
stay legacy::held_twin_s
stay legacy::held_twin_twin
stay legacy::held_twin_t
stay legacy::lone_twin_s
stay legacy::at_edge_s
stay legacy::at_edge_t
stay legacy::moving_twin_s
stay legacy::moving_twin_t
",
        rounds: 1,
        refusals: &[],
        causes: &[],
        views: READ_ONE,
        extra: &[(ALT, "\
int if_only_p() { return legacy::if_only_hidden(); }
int else_only_p() { return legacy::else_only_hidden(); }
int next_to_mover_p() { return acme::next_to_mover_hidden(); }
int held_twin_p() { return legacy::held_twin_s() + legacy::held_twin_twin() + legacy::held_twin_t(); }
int lone_twin_p() { return acme::lone_twin_lead() + legacy::lone_twin_s() + acme::lone_twin_tail(); }
int at_edge_p() { return legacy::at_edge_s() + acme::at_edge_m() + acme::at_edge_n() + legacy::at_edge_t(); }
int moving_twin_p() { return legacy::moving_twin_s() + acme::moving_twin_m() + legacy::moving_twin_t(); }
")],
    },
    Example {
        name: "mixed-chain-pins-only-inner-mover",
        post: "\
namespace acme {
int lead() { return 0; } } namespace legacy {
#ifndef ALT
int s() { return 1; }
int inner_mover() { return 2; }
#else
int s() { return 3; }
#endif
} namespace acme { int tail() { return 4; }
}
int use() { return acme::lead() + legacy::s() + acme::tail(); }
",
        rounds: 2,
        refusals: &["refuse(cond_split) a.cpp:3:1 pin legacy::inner_mover()"],
        causes: &[],
        source: "namespace legacy {\nint lead() { return 0; }\n#ifndef ALT\nint s() { return 1; }\nint inner_mover() { return 2; }\n#else\nint s() { return 3; }\n#endif\nint tail() { return 4; }\n}\nint use() { return legacy::lead() + legacy::s() + legacy::tail(); }\n",
        policy: STAY,
        views: READ_ONE,
        extra: &[(ALT, "int p() { return acme::lead() + legacy::s() + acme::tail(); }")],
    },
    Example {
        name: "middle-elif-unread",
        post: "\
namespace acme {
int lead() { return 0; } } namespace legacy {
#if defined(FIRST)
int s() { return 1; }
#elif defined(MIDDLE)
int s() { return 2; }
#else
int s() { return 3; }
#endif
} namespace acme { int tail() { return 4; }
}
int use() { return acme::lead() + legacy::s() + acme::tail(); }
",
        rounds: 1,
        refusals: &[],
        causes: &[],
        source: THREE_ARMS,
        policy: STAY,
        views: FIRST_AND_LAST,
        extra: &[(MIDDLE, "int p() { return acme::lead() + legacy::s() + acme::tail(); }")],
    },
    Example {
        name: "all-arms-read",
        post: "\
namespace acme {
int lead() { return 0; }
#if defined(FIRST)
} namespace legacy { int s() { return 1; } } namespace acme {
#elif defined(MIDDLE)
} namespace legacy { int s() { return 2; } } namespace acme {
#else
} namespace legacy { int s() { return 3; } } namespace acme {
#endif
int tail() { return 4; }
}
int use() { return acme::lead() + legacy::s() + acme::tail(); }
",
        rounds: 1,
        refusals: &[],
        causes: &[],
        source: THREE_ARMS,
        policy: STAY,
        views: ALL_THREE,
        extra: &[],
    },
    Example {
        name: "conditional-inside-stayer-class",
        post: "\
namespace acme {
} namespace legacy { int s() { return 0; } } namespace acme {
#ifdef FIRST
} namespace legacy { struct S {
#ifdef MIDDLE
int y;
#endif
int x;
}; } namespace acme {
#endif
int m() { return 1; }
}
",
        rounds: 1,
        refusals: &[],
        causes: &[],
        source: "namespace legacy {\nint s() { return 0; }\n#ifdef FIRST\nstruct S {\n#ifdef MIDDLE\nint y;\n#endif\nint x;\n};\n#endif\nint m() { return 1; }\n}\n",
        policy: "stay legacy::s\nstay legacy::S\n",
        views: &[("a.cpp", &["-DFIRST", "-DMIDDLE"]), ("a.cpp", FIRST), ("a.cpp", EMPTY)],
        extra: &[],
    },
    Example {
        name: "scope-changing-unread-arm",
        post: SCOPE_CHANGING_ARM,
        rounds: 2,
        refusals: &["refuse(stay_not_honoured) a.cpp:1:1 pin legacy::lead(), legacy::tail()"],
        causes: &["placement:conditional_arm_changes_scope"],
        source: SCOPE_CHANGING_ARM,
        policy: STAY,
        views: READ_ONE,
        extra: &[(ALT, "int p() { return legacy::s() + legacy::shifted::tail(); }")],
    },
    Example {
        name: "unread-include-before-root",
        post: "\
#ifdef ALT
#include \"empty.h\"
#endif
int outside() { return 0; }
namespace acme { } namespace legacy {
#ifdef ALT
int s() { return 1; }
#else
int s() { return 2; }
#endif
} namespace acme { int m() { return 3; }
}
",
        rounds: 1,
        refusals: &[],
        causes: &[],
        source: "#ifdef ALT\n#include \"empty.h\"\n#endif\nint outside() { return 0; }\nnamespace legacy {\n#ifdef ALT\nint s() { return 1; }\n#else\nint s() { return 2; }\n#endif\nint m() { return 3; }\n}\n",
        policy: STAY,
        views: READ_ONE,
        extra: &[(ALT, "int p() { return legacy::s() + acme::m(); }")],
    },
];

/// WP-436 and spec/migrate.md §4.4. An unread chain is placed as one unit.
#[test]
fn wp436_conditional_wrap_images() {
    for example in EXAMPLES {
        let main = [("a.cpp", example.source)];
        let with_header = [main[0], ("empty.h", "#pragma once\n")];
        let files =
            if example.name == "unread-include-before-root" { &with_header[..] } else { &main[..] };
        let c =
            run_checked(&case(example.name, example.policy, files, Some(example.views)), &rule());
        assert_eq!(c.post_of("a.cpp"), example.post, "{}: image", example.name);
        if example.name == "unread-include-before-root" {
            assert_eq!(c.post_of("empty.h"), "#pragma once\n", "{}: include", example.name);
        }
        assert_eq!(c.rounds.len(), example.rounds, "{}: rounds", example.name);
        assert_eq!(c.refusals(0), example.refusals, "{}: refusals", example.name);
        assert_eq!(causes(&c, 0), example.causes, "{}: causes", example.name);
        for round in 1..example.rounds {
            assert!(c.refusals(round).is_empty(), "{}: round {}", example.name, round);
        }
        assert_eq!(c.clang.len(), example.views.len(), "{}: observers", example.name);
        c.assert_clang_ok();
        assert_eq!(c.verify, "verified", "{}", example.name);
        for &(flags, probe) in example.extra {
            let code = format!("#include \"a.cpp\"\n{probe}\n");
            let result = clang_check(example.name, &c.post, flags, &code);
            assert_eq!(result, "ok", "{}: unread configuration {flags:?}", example.name);
        }
    }
}
