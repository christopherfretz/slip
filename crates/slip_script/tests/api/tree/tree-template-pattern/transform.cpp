// spec: §6.9 rule 7

// The tree of a template is its pattern's once; instantiations are never walked.
#include <slip/meta.h>

using namespace slip;

constexpr std::string dec(std::size_t n) {
  if (n == 0) return "0";
  std::string s;
  for (; n > 0; n /= 10) s.insert(s.begin(), static_cast<char>('0' + (n % 10)));
  return s;
}

consteval void transform() {
  auto tmpls = nodes_of(syntax::template_declaration);
  report(severity::note, "templates=" + dec(tmpls.size()));
  for (info t : tmpls) {
    report(severity::note,
           "template " + identifier_of(t) +
               " binaries=" + dec(nodes_of(syntax::binary, t).size()) +
               " tparams=" + dec(children_of(t, part::template_parameters).size()));
  }

  // Pattern of `Pair` is a `class_definition` once (never instantiated
  // `Pair<int>` or `Pair<double>`); pattern of `add` is a `function_declaration`
  // once (SF3).
  report(severity::note,
         "classes=" + dec(nodes_of(syntax::class_definition).size()));
  report(severity::note,
         "functions=" + dec(nodes_of(syntax::function_declaration).size()));
}
