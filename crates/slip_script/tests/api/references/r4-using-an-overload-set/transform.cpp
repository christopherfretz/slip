// spec: §6.5 rule 4
// A using-declaration names every function of the overload set, and a class of
// the same name: one declarative reference to each, all with one extent and
// one name range. A function declared after the using-declaration is not named
// by it; nor is a member of the base class that a member of the derived class
// hides (`B::m(long)`): it is not brought in.
#include <slip/meta.h>

using namespace slip;

consteval void transform() {
  for (info e : lookup("n::f"))
    for (info r : references_to(e))
      report(r, severity::note,
             (is_declarative(r) ? "names " : "uses ") + display_string_of(referent_of(r)));
  std::vector<range> names;
  for (info e : lookup("B::m"))
    for (info r : references_to(e)) {
      report(name_range_of(r), severity::note, "names " + display_string_of(referent_of(r)));
      names.push_back(name_range_of(r));
    }
  if (names.size() == 2 && names[0] == names[1])
    report(severity::note, "B::m: two references with one name range");
}
