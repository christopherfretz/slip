zz probes of WP-268 re-check 2 (not for merge). Each probe dir has pre/m.cpp, post/m.cpp, optional flags.
- mk.sh makes a probe; run.sh <dir> runs slip parse/declare/verify (rule relocate legacy => :: acme) with the
  built slip (RUNS= picks the work dir); clang.sh <dir>... runs clang++-19 -fsyntax-only and -c on both sides
  and compares symbols.
- x01..x35, y01..y17: neighbours of the bug class "verify says verified where clang rejects the post-image
  because Kiln accepts an attribute clang diagnoses" (other spellings, positions, targets, pragma, -Werror),
  plus y15/y16 (Android non-strict future `availability` on an extern function/variable: clang accepts but
  the undefined symbol turns GLOBAL -> WEAK).
- c01..c06: the PR's running controls re-made as probes.
- logs/clang-all.log: clang 19.1.7 on every probe. logs/probes-head.log: slip at the Slip pin (Kiln d3d1d6964).
  logs/probes-k4306r1.log: slip rebuilt against Kiln 45689b901 (WP-4306 r1 on WP-4305; the wp/4306 tip
  e725b5a3c does not build with this Slip: snapshot schema pins). logs/probes-k4307r1.log: Kiln 1ff41c089
  (WP-4307 r1 on WP-4308), with a one-line local `dump_written_ref_census: _` in slip_kiln snippet.rs (not
  committed). logs/*wp268*.log: the PR's wp268_/wp261_ tests incl. ignored at each Kiln.
