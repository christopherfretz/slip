// spec: §6.9 rule 1
// What is not written is not a node: a conversion, an implicit `this`, a
// default argument at the call that uses it, a defaulted member, the
// variables a range-based `for` declares for itself. And a template
// instantiated twice has the nodes of its pattern, once.
#include <slip/meta.h>

using namespace slip;

consteval std::string count(syntax s) {
  std::string all;
  for (info n : nodes_of(s)) all += " [" + (extent_of(n) ? source_text_of(extent_of(n)) : "-") + "]";
  return all;
}

consteval void transform() {
  report(severity::note, "calls:" + count(syntax::call));
  report(severity::note, "casts:" + count(syntax::cast));
  report(severity::note, "constructions:" + count(syntax::construction));
  report(severity::note, "functions:" + count(syntax::function_declaration));
  report(severity::note, "literals:" + count(syntax::literal));
  report(severity::note, "names:" + count(syntax::name));
  report(severity::note, "this:" + count(syntax::this_expression));
  report(severity::note, "variables:" + count(syntax::variable_declaration));
}
