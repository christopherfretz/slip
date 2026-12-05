zz probes of WP-268 re-check 3 (not for merge). Each probe dir has pre/m.cpp, post/m.cpp, optional flags.
mk.sh / run.sh / clang.sh as in review-probes/268r2 (clang.sh also dumps Mach-O/COFF symbols with llvm-nm-19 -m).
- z01..z08 Darwin/iOS availability, w01..w08 Windows __declspec: Kiln rejects every pre-image on Apple and
  MSVC targets (declare fails closed); z05/w08 are Linux controls.
- p01..p08 `#pragma clang attribute` subject sets / `#pragma weak`; k01..k11 weak, weak_import, attributes on
  redeclarations; q01..q03 clang-19-error / clang-22-warning subject cells (Kiln -fclang-compat=22 default).
- c01..c07 the PR's running controls (m03, m24, a04, vecreturn class, uncalled error both spellings, y17).
- logs/clang-probes.log: clang 19.1.7 (syntax, -c, symbol compare). logs/probes-head.log: slip at the pin.
  logs/pins-clang.log: clang 19 on every PR pin image (pre accepted, post diagnostic text).
  logs/ignored.log: `--ignored wp268_` at the head. logs/cpu.txt: verify CPU head vs main back to back.
