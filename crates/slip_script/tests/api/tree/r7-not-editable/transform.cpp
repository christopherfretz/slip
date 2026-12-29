// spec: §6.9 rule 7
// owned: no
// `is_editable(n)` is `is_editable(extent_of(n))`: false in a file Slip may
// not edit, for a node that has an extent.
#include <slip/meta.h>

using namespace slip;

consteval void check(bool ok, std::string_view what) {
  report(severity::note, std::string(what) + (ok ? ": yes" : ": NO"));
}


consteval void transform() {
  info n = nodes_of(syntax::function_declaration)[0];
  check(static_cast<bool>(extent_of(n)), "it has an extent");
  check(!is_editable(n), "it is not editable");
}
