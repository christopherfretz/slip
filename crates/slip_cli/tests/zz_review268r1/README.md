zz probes of WP-268 re-check 1 (not for merge). Each probe dir has pre/m.cpp, post/m.cpp, optional flags.
- run.sh <dir>: slip parse/declare/verify (rule relocate legacy => :: acme) with the built slip.
- clang.sh <dir>...: clang++-19 -fsyntax-only and -c on both sides, symbol compare.
- s01: a pre-image Kiln rejects -> declare fails (what WP-4305 does to a01/a02/a03/sw04/a04).
- m01..m26: wider WA hunt (availability on members/classes, strict/introduced/replacement, pragma; abi_tag,
  inline-ns visibility, section/used/retain/weak/target/target_clones). probes-m.log holds slip's answers.
- gen-sweep.sh + sweep-names.txt: every Kiln attr_triage class B/C name clang++-19 rejects on a namespace
  opening (sweep-clang.txt); sweep-slip-noargs.txt slip's verdict; sweep-args.txt / sweep-slip-args.txt the
  same with valid arguments.
