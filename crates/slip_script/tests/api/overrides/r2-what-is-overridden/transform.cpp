// spec: §6.9 rules 2 and 3
// `overrides_of` gives what a function overrides directly: with `override`,
// with `final`, with neither; with a covariant return type; the one
// overload with the same parameters; one function of each base. It gives
// nothing for a function that is not virtual, though it hides one of the same
// name. `overriders_of` is the same record read the other way.
#include <slip/meta.h>

using namespace slip;

consteval void list(info f, std::string_view what, const std::vector<info>& found) {
  std::string s(what);
  for (info x : found) s += " " + display_string_of(x);
  if (found.empty()) s += " none";
  report(f, severity::note, s);
}

consteval void transform() {
  for (std::string_view name :
       {"A::f", "B::f", "C::f", "A::covariant", "B::covariant", "A::o", "B::o", "A::hidden", "B::hidden",
        "I1::z", "I2::z", "J::z", "K::f"})
    for (info f : lookup(name)) {
      list(f, "overrides:", overrides_of(f));
      list(f, "overridden by:", overriders_of(f));
    }
}
