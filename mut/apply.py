import sys
W='/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-178b/'
M={
 # neon M1: SF-A extra-refusal check dropped
 'N1': ('xtask/src/transform/run.rs', 'if line.starts_with("refuse(") && !expected_refuses.contains(line) {', 'if false && line.starts_with("refuse(") && !expected_refuses.contains(line) {'),
 # neon M4: stderr `slip: ` prefix strip dropped
 'N4': ('xtask/src/transform/run.rs', '.any(|line| line == req || line.strip_prefix("slip: ") == Some(req.as_str()));', '.any(|line| line == req);'),
 # mine X1: extra-refusal check only when expect.txt has refusals (refused cases only)
 'X1': ('xtask/src/transform/run.rs', 'if line.starts_with("refuse(") && !expected_refuses.contains(line) {', 'if !expected_refuses.is_empty() && line.starts_with("refuse(") && !expected_refuses.contains(line) {'),
 # mine X2: has_refuse counts any line containing "refuse" (so `state refused` alone satisfies it)
 'X2': ('xtask/src/transform/test_file.rs', '        if line.starts_with("refuse(") {\n            has_refuse = true;', '        if line.contains("refuse") {\n            has_refuse = true;'),
 # mine X3: s6_4's skip branch no longer fails under SLIP_REQUIRE_ALL=1
 'X3': ('xtask/tests/transform.rs', '            std::env::var_os("SLIP_REQUIRE_ALL").is_none_or(|v| v != "1"),\n            "s6_4_clang_lint: required', '            true || std::env::var_os("SLIP_REQUIRE_ALL").is_none_or(|v| v != "1"),\n            "s6_4_clang_lint: required'),
 # mine X4: judge no longer sets clang_skipped when clang is absent (MF-2 path, compiler-free in s6_4)
 'X4': ('xtask/src/transform/run.rs', 'report.clang_skipped = true;', 'report.clang_skipped = false;'),
 # mine X5: extra-refusal loop stops at the first refuse( line of stdout
 'X5': ('xtask/src/transform/run.rs', '                i + 1\n            ));\n        }\n    }\n    None', '                i + 1\n            ));\n        }\n        if line.starts_with("refuse(") { break; }\n    }\n    None'),
}
f,o,n=M[sys.argv[1]]
p=W+f; s=open(p).read()
assert s.count(o)==1, (sys.argv[1], s.count(o))
open(p,'w').write(s.replace(o,n,1)); print('applied',sys.argv[1],f)
