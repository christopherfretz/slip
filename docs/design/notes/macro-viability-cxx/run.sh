#!/bin/sh
# clang++-19 proof set for docs/design/notes/macro-viability.md. Rewrites RESULTS.txt.
cd "$(dirname "$0")" || exit 1
T=$(mktemp -d); CXX="clang++-19 -std=c++20 -w"
c() { if $CXX "$@" -o "$T/a" 2>"$T/err"; then "$T/a"; echo "compiles, exit $?"; else echo "ill-formed: $(grep -m1 -o 'error: .*' "$T/err" | cut -c8-110)"; fi; }
{
echo "p1 qualifier + pasted anchor   as written, all in llvm        : $(c -DPRE p1_q_pasted.cpp)"
echo "p1 qualifier + pasted anchor   all moved, bodies unedited     : $(c -DMOVED p1_q_pasted.cpp)"
echo "p1 qualifier + pasted anchor   all moved, qualifier respelled : $(c -DMOVED -DQSITE p1_q_pasted.cpp)"
echo "p1 qualifier + pasted anchor   enum pinned, bodies unedited   : $(c -DTWOVIEW p1_q_pasted.cpp)"
echo "p1 qualifier + pasted anchor   enum pinned, qualifiers rooted : $(c -DTWOVIEW -DQSITE p1_q_pasted.cpp)"
echo "p2 .def under 4 definitions    as written, all in llvm        : $(c -DPRE p2_xmacro_def.cpp)"
echo "p2 .def under 4 definitions    users moved, unedited          : $(c -DTWOVIEW p2_xmacro_def.cpp)"
echo "p2 .def under 4 definitions    users moved, bodies' qualifier : $(c -DTWOVIEW -DQSITE p2_xmacro_def.cpp)"
echo "p2 .def under 4 definitions    users moved, .def args edited  : $(c -DTWOVIEW -DARGEDIT p2_xmacro_def.cpp)"
echo "p3 namespace alias             nothing left in llvm           : $(c -DALL_MOVED p3_alias.cpp)"
echo "p3 namespace alias             llvm still a namespace         : $(c -DTWO_VIEW p3_alias.cpp)"
echo "p3 namespace alias             alias first, then namespace    : $(c -DTWO_VIEW_ALIAS_FIRST p3_alias.cpp)"
echo "p4 bridge                      before (no bridge, all in llvm): $(c p4_bridge.cpp)"
echo "p4 bridge                      using-directive                : $(c -DDIRECTIVE p4_bridge.cpp)"
echo "p4 bridge                      using-directive, nested view   : $(c -DDIRECTIVE -DNESTED_VIEW p4_bridge.cpp)"
echo "p4 bridge                      using-declarations (C++20)     : $(c -DDECLARATION p4_bridge.cpp)"
echo "p5 no written qualifier        as written, all in llvm        : $(c -DPRE p5_carrier.cpp)"
echo "p5 no written qualifier        user moved, unedited           : $(c p5_carrier.cpp)"
echo "p5 no written qualifier        argument respelled             : $(c -DARG_EDIT p5_carrier.cpp)"
echo "p5 no written qualifier        inserted before the carrier    : $(c -DINSERT p5_carrier.cpp)"
echo "p5 no written qualifier        inserted after ##              : $(c -DINSERT_AFTER p5_carrier.cpp)"
echo "p6a split family               as written                     : $(c -DSPLIT p6_refuse.cpp)"
echo "p6a split family               qualifier respelled for B      : $(c -DSPLIT -DBODY_MASON p6_refuse.cpp)"
echo "p6a split family               unrooted, both views visible   : $(c -DSPLIT -DBODY_UNROOTED p6_refuse.cpp)"
echo "p6a split family               pinned together, as written    : $(c -DTOGETHER p6_refuse.cpp)"
echo "p6a split family               moved together, respelled      : $(c -DTOGETHER_MOVED -DBODY_MASON p6_refuse.cpp)"
echo "p6b root from a pasted argument as written                    : $(c -DROOT_ARG p6_refuse.cpp)"
echo "p6b root from a pasted argument argument respelled            : $(c -DROOT_ARG -DARG_EDITED p6_refuse.cpp)"
} > RESULTS.txt
rm -f "$T/a" "$T/err"; rmdir "$T"; cat RESULTS.txt
