// spec: §6.5 rule 4
// Declarative contexts in the pattern of a template: what does not depend on a
// parameter was resolved while the template was parsed, and is returned once,
// however often the template is instantiated: a using-declaration and a
// using-directive in a body, a concept that constrains a parameter, a
// designator of a type that does not depend on one, and the qualifiers of
// members defined out of their class, a class template's too.
#include <slip/meta.h>

using namespace slip;

// Every reference to each entity of these names, at its extent: `names` for a
// declarative one, `uses` for another.
consteval void show(std::initializer_list<std::string_view> names) {
  for (std::string_view name : names)
    for (info e : lookup(name)) {
      std::vector<info> all = references_to(e);
      if (all.empty()) report(severity::note, std::string(name) + ": no reference");
      for (info r : all)
        report(r, severity::note, (is_declarative(r) ? "names " : "uses ") + std::string(name));
    }
}

consteval void transform() {
  show({"n", "n::f", "n::C", "n::P::x", "n::B", "n::B::b", "W"});
}
