import sys
W = "/Volumes/AgentWork/slip-helper/slip/.worktrees/review-256r1/"
REFUSAL = (
    "        if parsed.bin_exes.contains_key(&key) {\n"
    "            return Err(format!(\n"
    "                \"cargo JSON stream line {lineno}: a second `bin` artifact `{target_name}` of package `{package_id}`\"\n"
    "            ));\n"
    "        }\n"
)
M = {
    # MS1: the parser collapses a second bin artifact onto the last again.
    "MS1": ("xtask/src/test_runner.rs", REFUSAL, ""),
    # MA: `example` kinds enter `bin_exes`.
    "MA": ("xtask/src/test_runner.rs",
           "        && target_kind.iter().any(|k| k == \"bin\")\n",
           "        && target_kind.iter().any(|k| k == \"bin\" || k == \"example\")\n"),
    # MO: `out_dirs` keeps the first run.
    "MO": ("xtask/src/test_runner.rs",
           "        parsed.out_dirs.insert(pkg_id.to_owned(), PathBuf::from(out_dir));\n",
           "        parsed.out_dirs.entry(pkg_id.to_owned()).or_insert_with(|| PathBuf::from(out_dir));\n"),
    # MK (mine): over-refusal, a second bin of the same NAME in any package.
    "MK": ("xtask/src/test_runner.rs",
           "        if parsed.bin_exes.contains_key(&key) {\n",
           "        if parsed.bin_exes.keys().any(|(_, n)| n == target_name) {\n"),
}
f, a, b = M[sys.argv[1]]
p = W + f
t = open(p).read()
assert t.count(a) == 1, (sys.argv[1], t.count(a))
open(p, "w").write(t.replace(a, b))
print(f)
