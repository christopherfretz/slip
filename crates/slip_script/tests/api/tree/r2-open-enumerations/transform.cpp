// spec: §6.9 "Both enumerations are open"
// A value this version does not have is representable and is no error:
// `nodes_of` and `children_of` are empty, `child_of` is null. A walk that
// knows only the names it wants, with a `default`, goes through nodes it does
// not know (here a statement of `asm`, `other_statement`, and what holds the
// names).
#include <slip/meta.h>

using namespace slip;

consteval void check(bool ok, std::string_view what) {
  report(severity::note, std::string(what) + (ok ? ": yes" : ": NO"));
}


consteval int names(info n) {
  switch (syntax_of(n)) {
    case syntax::name: return 1;
    default: {
      int all = 0;
      for (info c : children_of(n)) all += names(c);
      return all;
    }
  }
}

consteval void transform() {
  info f = nodes_of(syntax::function_declaration)[0];
  constexpr syntax later = static_cast<syntax>(4000000000u);
  constexpr part later_part = static_cast<part>(4000000000u);
  check(static_cast<unsigned>(later) == 4000000000u, "a value of a later version is representable");
  check(nodes_of(later).empty() && nodes_of(later, f).empty(), "it has no nodes");
  check(children_of(f, later_part).empty(), "no child is that part");
  check(!child_of(f, later_part), "nor is one");
  check(nodes_of(syntax::none).empty(), "nodes_of(syntax::none) is empty");
  check(children_of(f, part::none).empty(), "no child is part::none");
  check(names(f) == 3, "the names in f");
}
