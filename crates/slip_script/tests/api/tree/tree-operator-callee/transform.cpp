// spec: §6.9 rule 6
// Operator callee: a user-defined operator (`Logic &&`, `Num ==`, rewritten
// `Num !=`) has a callee via `callee_of`; a built-in operator (`bool &&`,
// `int ==`, `!bool`) has none (null `info`); `operator_of` reports the
// written operator in every case.
#include <slip/meta.h>

using namespace slip;

consteval const char* op_name(op o) {
  switch (o) {
    case op::logical_not: return "!";
    case op::logical_and: return "&&";
    case op::logical_or: return "||";
    case op::equal: return "==";
    case op::not_equal: return "!=";
    default: return "other";
  }
}

consteval void transform() {
  info fn = declarations_of(lookup("check")[0])[0];
  for (info b : nodes_of(syntax::binary, fn)) {
    info callee = callee_of(b);
    report(severity::note,
           std::string("binary ") + source_text_of(extent_of(b)) +
               " op=" + op_name(operator_of(b)) +
               " callee=" + (callee ? "user" : "builtin"));
  }
  for (info u : nodes_of(syntax::unary, fn)) {
    info callee = callee_of(u);
    report(severity::note,
           std::string("unary ") + source_text_of(extent_of(u)) +
               " op=" + op_name(operator_of(u)) +
               " callee=" + (callee ? "user" : "builtin"));
  }
}
