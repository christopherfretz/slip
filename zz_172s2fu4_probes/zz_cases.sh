#!/bin/bash
# Creates the CLI cases of the review of PR #70 (Q2) under $R/cases.
set -eu
R=/build/slip-helper/zz-review172s2fu4/cases
RULES='relocate legacy => :: acme
relocate acme => :: modern
enumerate'
mk() { # mk <case> ; files from stdin as "@@ path" sections
  local C=$R/$1; mkdir -p "$C"; local cur=""
  while IFS= read -r line; do
    if [[ "$line" == "@@ "* ]]; then cur="$C/${line#@@ }"; mkdir -p "$(dirname "$cur")"; : > "$cur"; else printf '%s\n' "$line" >> "$cur"; fi
  done
}
decl() { # decl <case> <variant> <lines...>
  local C=$R/$1; mkdir -p "$C/v-$2"; { echo "$RULES"; shift 2; printf '%s\n' "$@"; } > "$C/v-$2.txt"
}
# --- Q2a: one unnamed namespace per file, same-named member in both
mk two-files <<'EOF'
@@ tus
a.cpp
b.cpp
@@ pre/a.cpp
namespace legacy { int g() { return 1; } }
namespace acme { namespace { int h() { return 2; } int ha() { return 5; } } int z() { return 3; } }
int u() { return legacy::g() + acme::h() + acme::ha() + acme::z(); }
@@ pre/b.cpp
namespace acme { namespace { int h() { return 4; } int hb() { return 6; } } }
int v() { return acme::h() + acme::hb(); }
@@ post/a.cpp
namespace acme { int g() { return 1; } namespace { int h() { return 2; } int ha() { return 5; } } }
namespace modern { int z() { return 3; } }
int u() { return acme::g() + acme::h() + acme::ha() + modern::z(); }
@@ post/b.cpp
namespace acme { namespace { int h() { return 4; } int hb() { return 6; } } }
int v() { return acme::h() + acme::hb(); }
EOF
A='acme::(anonymous namespace)'
decl two-files M "members $A" "kept $A::h()" "kept $A::ha()" "kept $A::hb()"
decl two-files H "existing $A::h()" "existing $A::ha()" "existing $A::hb()" "kept $A::h()" "kept $A::ha()" "kept $A::hb()"
decl two-files E "members acme" "unlisted acme::z()" "kept $A::h()" "kept $A::ha()" "kept $A::hb()"
# --- Q2b: unnamed namespace nested in another unnamed namespace
mk nested <<'EOF'
@@ tus
a.cpp
@@ pre/a.cpp
namespace legacy { int g() { return 1; } }
namespace acme { namespace { int h() { return 2; } namespace { int n() { return 7; } } } int z() { return 3; } }
int u() { return legacy::g() + acme::h() + acme::n() + acme::z(); }
@@ post/a.cpp
namespace acme { int g() { return 1; } namespace { int h() { return 2; } namespace { int n() { return 7; } } } }
namespace modern { int z() { return 3; } }
int u() { return acme::g() + acme::h() + acme::n() + modern::z(); }
EOF
AA="$A::(anonymous namespace)"
decl nested M1 "members $A" "kept $A::h()" "kept $AA::n()"
decl nested M2 "members $A" "members $AA" "kept $A::h()" "kept $AA::n()"
decl nested H "existing $A::h()" "existing $AA::n()" "kept $A::h()" "kept $AA::n()"
decl nested Mi "members $AA" "existing $A::h()" "kept $A::h()" "kept $AA::n()"
# --- Q2c: unnamed namespace in a header included by two TUs
mk header <<'EOF'
@@ tus
a.cpp
b.cpp
@@ pre/h.h
#pragma once
namespace acme { namespace { int h() { return 2; } } }
@@ pre/a.cpp
#include "h.h"
namespace legacy { int g() { return 1; } }
namespace acme { int z() { return 3; } }
int u() { return legacy::g() + acme::h() + acme::z(); }
@@ pre/b.cpp
#include "h.h"
int v() { return acme::h(); }
@@ post/h.h
#pragma once
namespace acme { namespace { int h() { return 2; } } }
@@ post/a.cpp
#include "h.h"
namespace acme { int g() { return 1; } }
namespace modern { int z() { return 3; } }
int u() { return acme::g() + acme::h() + modern::z(); }
@@ post/b.cpp
#include "h.h"
int v() { return acme::h(); }
EOF
decl header M "members $A" "kept $A::h()"
decl header H "existing $A::h()" "kept $A::h()"
# --- Q2d: header unnamed ns + a second unnamed namespace in a.cpp itself, one member moving
mk header-mixed <<'EOF'
@@ tus
a.cpp
b.cpp
@@ pre/h.h
#pragma once
namespace acme { namespace { int h() { return 2; } } }
@@ pre/a.cpp
#include "h.h"
namespace legacy { int g() { return 1; } }
namespace acme { namespace { int k() { return 8; } int m() { return 9; } } int z() { return 3; } }
int u() { return legacy::g() + acme::h() + acme::k() + acme::m() + acme::z(); }
@@ pre/b.cpp
#include "h.h"
int v() { return acme::h(); }
@@ post/h.h
#pragma once
namespace acme { namespace { int h() { return 2; } } }
@@ post/a.cpp
#include "h.h"
namespace acme { int g() { return 1; } namespace { int k() { return 8; } } }
namespace modern { int z() { return 3; } namespace { int m() { return 9; } } }
int u() { return acme::g() + acme::h() + acme::k() + modern::m() + modern::z(); }
@@ post/b.cpp
#include "h.h"
int v() { return acme::h(); }
EOF
decl header-mixed M "members $A" "unlisted $A::m()" "kept $A::h()" "kept $A::k()"
decl header-mixed H "existing $A::h()" "existing $A::k()" "kept $A::h()" "kept $A::k()"
decl header-mixed Mnu "members $A" "kept $A::h()" "kept $A::k()"
for c in two-files nested header header-mixed; do
  for f in $R/$c/pre/*.cpp $R/$c/post/*.cpp; do clang++-19 -std=c++20 -Wall -Wno-unused-function -fsyntax-only -I$(dirname $f) $f || echo "COMPILE-FAIL $f"; done
done
echo made
