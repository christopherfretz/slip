#!/bin/sh
# clang 19 proofs for design 232r. Usage: sh run.sh   (writes RESULTS.txt)
cd "$(dirname "$0")" || exit 1
: > RESULTS.txt
for f in a1_pre a1_post_keep a1_post_respell a2_pre a2_post_respell a3_pre a3_post_bothmove_keep \
         a3s_pre a3s_post_split_keep a3s_post_split_respell a4_inline a5_frienddef \
         a6_pre a6_post_keep a6_post_respell \
         b1_pre b1_post_fold_keeps_root b1_post_positional_split \
         b2_pre b2_post_pinned b2_post_positional_split b3_pre b3_post_root_kept \
         b4_pre b4_post_directive_moves b4_post_user_requalified \
         b5_pre b5_post_directive_moves b5_post_user_requalified k3_path; do
  if clang++-19 -std=c++20 -w -o "$f.bin" "$f.cpp" 2> "$f.err"; then
    "./$f.bin"; echo "$f: compiles, exit $?" >> RESULTS.txt
  else
    echo "$f: ILL-FORMED: $(grep -m1 error "$f.err")" >> RESULTS.txt
  fi
  rm -f "$f.bin" "$f.err"
done
