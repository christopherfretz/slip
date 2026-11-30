// spec: §6.9 rule 6
#include <slip/meta.h>
using namespace slip;
constexpr std::string dec(std::size_t n) {
  if (n == 0) return "0";
  std::string s;
  for (; n > 0; n /= 10) s.insert(s.begin(), static_cast<char>('0' + (n % 10)));
  return s;
}
consteval void transform() {
  for (syntax s : {syntax::binary, syntax::unary}) {
    for (info b : nodes_of(s)) {
      info c = callee_of(b);
      report(severity::note, std::string(s == syntax::binary ? "binary " : "unary ") +
                                 source_text_of(extent_of(b)) + " op=" +
                                 dec(static_cast<unsigned>(operator_of(b))) +
                                 " callee=" + (c ? display_string_of(c) : std::string("null")));
    }
  }
  info t8 = declarations_of(lookup("t8")[0])[0];
  for (info n : nodes_of(syntax::name, t8)) {
    report(severity::note, "t8 name " + source_text_of(extent_of(n)) + " part=" +
                               dec(static_cast<unsigned>(part_of(n))) +
                               " kids=" + dec(children_of(n).size()));
  }
  // 08 §3.1 rule 9: a part the syntax does not have gives null/empty.
  info lit = nodes_of(syntax::literal)[0];
  try {
    info x = child_of(lit, part::operand);
    report(severity::note, std::string("rule9 child_of: ") + (x ? "node" : "null"));
  } catch (const error& e) {
    report(severity::note, "rule9 child_of: throws " + dec(static_cast<unsigned>(e.code())));
  }
}
