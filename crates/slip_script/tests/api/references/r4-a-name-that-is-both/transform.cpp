// spec: §6.5 rule 4
// A name in a macro argument, at tier 1 (§5.4). Written in a declarative
// context only, it is one declarative reference; expanded into a
// using-declaration and into a call, it is a declarative reference and a use,
// two references, with one extent when the argument is the whole name (`n::k`);
// twice into one kind, one reference.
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
  show({"n::f", "n::g", "n::h", "n::k"});
  // One range, and each kind of it once.
  std::vector<info> both = references_to(lookup("n::k")[0]);
  bool one = both.size() == 2 && extent_of(both[0]) && extent_of(both[0]) == extent_of(both[1]) &&
             is_declarative(both[0]) != is_declarative(both[1]);
  report(severity::note, one ? "n::k: two references with one extent" : "n::k: otherwise");
}
