// spec: §6.5 rule 4
// The declarative contexts, one line of the subject each: a
// using-declaration, a using-enum-declaration, a using-directive, a namespace
// alias's target, the qualifier of a declarator (`int n::f`) and of a class
// head (`struct n::S`), a class declared again (`class X;`) and one named by a
// friend declaration, an explicit specialisation's and an explicit
// instantiation's target, a concept name, a designator. Each name of them is
// a reference of which `is_declarative` is true. A template argument written
// inside a declarator's qualifier (`n::A`) is a use, and so is an elaborated
// type specifier that does not declare (`struct n::A* pa;`). The two feature
// tests of the names that are still not returned are not defined.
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
  show({"n", "n::A", "n::E", "n::f", "n::W", "n::W::k", "n::C", "n::P", "n::P::x", "n::S", "n::t",
        "n::t2", "X"});
#ifndef __slip_lib_meta_declarative_references
  report(severity::note, "__slip_lib_meta_declarative_references is not defined");
#endif
#ifdef __slip_lib_meta_dependent_references
  report(severity::note, "__slip_lib_meta_dependent_references is defined");
#endif
#ifdef __slip_lib_meta_imported_references
  report(severity::note, "__slip_lib_meta_imported_references is defined");
#endif
}
