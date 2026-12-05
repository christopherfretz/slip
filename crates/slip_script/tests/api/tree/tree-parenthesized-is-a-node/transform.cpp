// spec: §6.9 rule 1
// A parenthesised expression IS a node (`syntax::parenthesized`, singular
// `part::operand`), never stripped like implicit wrappers.
#include <slip/meta.h>

using namespace slip;

constexpr std::string dec(std::size_t n) {
  if (n == 0) return "0";
  std::string s;
  for (; n > 0; n /= 10) s.insert(s.begin(), static_cast<char>('0' + (n % 10)));
  return s;
}

consteval const char* sname(syntax s) {
  switch (s) {
    case syntax::parenthesized: return "parenthesized";
    case syntax::literal: return "literal";
    case syntax::binary: return "binary";
    case syntax::name: return "name";
    case syntax::call: return "call";
    default: return "other";
  }
}

consteval void transform() {
  info fn = declarations_of(lookup("test_parens")[0])[0];
  auto parens = nodes_of(syntax::parenthesized, fn);
  report(severity::note, "parens=" + dec(parens.size()));
  for (info p : parens) {
    info opnd = child_of(p, part::operand);
    report(severity::note,
           source_text_of(extent_of(p)) + " -> " + sname(syntax_of(opnd)) + " " +
               source_text_of(extent_of(opnd)) +
               " parent=" + sname(syntax_of(parent_node_of(p))));
  }
}
