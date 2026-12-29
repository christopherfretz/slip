#!/bin/sh
# Run from a clean copy of keys-excerpt with Kiln 10fb7ab215fa on PATH.
# Keep every line for each key. The printer elides _V2 in std::error_category.
# 13e123453119 is declared at compare:529. Its unresolved uses are at 535 and 537.
# The second tiny reader selects the int, char * case (27db89741951).
set -eu
cp ../rename-unresolved/reader.cpp reader.cpp
sed 's/old_name/new_name/g' reader.cpp >image.cpp
printf '%s\n' '#include <concepts>' 'static_assert(!std::__detail::__weakly_eq_cmp_with<int, char *>);' >weak.cpp
dump() {
  kiln++ --gcc-install-dir=/usr/lib/gcc/$(uname -m)-linux-gnu/13 -std=gnu++23 -DNDEBUG -fsyntax-only -fkiln-dump-written-refs -fkiln-written-ref-keys "$1"
}
dump reader.cpp >source 2>&1
dump image.cpp >image 2>&1
dump weak.cpp >weak 2>&1
ptr=' key=sat:std::__detail::__3way_builtin_ptr_cmp@compare:529:15<const std::error_category *, const std::error_category *>'
eq=' key=sat:std::__detail::__weakly_eq_cmp_with@concepts:294:15<int, char *>'
grep -F "$ptr" source >compare.txt
grep -F "$ptr" image >image.txt
cmp compare.txt image.txt
grep -F "$eq" weak >concepts.txt
