// spec: §6.9 rules 2 and 3
// Overriding is resolved for a class, so for a template it is what its
// instantiations in the unit resolved: the answers for a member of a class
// template are those of the member itself and of every member made from it.
// `TI::t` overrides `TB<int>::t`, and `TB::t` as written is overridden by
// it. A base class that does not depend on a parameter is resolved in the
// template as written too. The template member an answer was made from is
// found by its name in the scope it is a member of.
#include <slip/meta.h>

using namespace slip;

consteval void list(info f, std::string_view what, const std::vector<info>& found) {
  std::string s(what);
  for (info x : found) s += " " + display_string_of(x);
  if (found.empty()) s += " none";
  report(f, severity::note, s);
}

consteval void transform() {
  for (std::string_view name : {"TB::t", "TI::t", "TD::t", "A::f", "TE::f"})
    for (info f : lookup(name)) {
      list(f, "overrides:", overrides_of(f));
      list(f, "overridden by:", overriders_of(f));
    }
}
