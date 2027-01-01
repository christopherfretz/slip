#!/usr/bin/env bash
# hand-first.sh ROOT
#
# The hand edits that need no trial, each a commit of the stand-in's repository, each only where its text is
# found exactly once. Run in ROOT after prepare.sh and the patches.
set -euo pipefail
cd "$(realpath "$1")/src/clang"
one() {  # one FILE OLD NEW SUBJECT
  python3 -I - "$1" "$2" "$3" <<'PY'
import sys
f, old, new = sys.argv[1:]
t = open(f).read()
assert t.count(old) == 1, (f, t.count(old))
open(f, 'w').write(t.replace(old, new))
PY
  git add "$1"; git commit -qm "$4"; echo "$(git rev-parse --short=12 HEAD) $4"
}
one include/clang/AST/CharUnits.h '  }; // class CharUnit
} // namespace clang

inline clang::CharUnits operator* (clang::CharUnits::QuantityType Scale,
                                   const clang::CharUnits &CU) {
  return CU * Scale;
}
' '  }; // class CharUnit

inline CharUnits operator* (CharUnits::QuantityType Scale,
                            const CharUnits &CU) {
  return CU * Scale;
}
} // namespace clang
' 'The operator of a scale and CharUnits is in the namespace of CharUnits'
one lib/AST/CommentSema.cpp 'MinPossibleEditDistance = abs((int)' 'MinPossibleEditDistance = ::abs((int)' 'The edit distance calls the global abs'
one lib/ExtractAPI/API.cpp 'void MacroDefinitionRecord::anchor() {}' 'void clang::extractapi::MacroDefinitionRecord::anchor() {}' 'The record of a macro definition is named with its namespace'
