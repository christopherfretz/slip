// spec: §6.5 rule 4
// The named gaps: declarative contexts for which the front end records no
// entity, or no context. A using-declaration that names a member of a
// parameter, a designator of a type that depends on one, and a friend
// declaration of a member of a class with dependent arguments are no
// references to what an instantiation finds there: a rename leaves them as
// they are written. The qualifier of an explicit instantiation of a function
// template is given as a use.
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
  show({"B::x", "B::type", "O", "O::q", "n", "n::tf"});
}
