zz probes of WP-268 re-check 4 (not for merge). Probe dirs: pre/m.cpp, post/m.cpp, flags.
- t01..t12 templates (class-template members, function templates, explicit specializations), m01..m04 macros
  (object-like, function-like, _Pragma), p01..p07 more `#pragma clang attribute` subject rules, u01..u10 other
  attributes in the class (unavailable, obsoleted, diagnose_if, enable_if, -Werror=deprecated, ns-level future).
- run.sh (slip at the pin), clang.sh (clang 19.1.7), kiln.sh (Kiln main 8b81b8c0a at both compat levels).
- verify/zz_review268r4.rs (hooked at the end of wp268_neighbours.rs): zz_r4_dump_sources, zz_r4_slip_column.
- hashcheck.py (gen_impl.py = implementer's generator; recomputes the evidence hash), cmp_clang.py, cmp_kiln.py,
  ev_r2.sh (regenerates the two SF-2 TSVs), mutants.py, cpu.sh.
- logs/: clang-all.log + kiln-all.log (all 2416 shapes), slip-column.tsv, ignored.log, mutants.txt, cpu/,
  probes-head.log, clang-probes.log, kiln-main-probes.log, r3-probes-head.log, kiln-main-r3-probes.log, ev-*.tsv.
