// spec: §6.9 rule 6
// Operator callee: a user-defined operator (`Logic &&`, `Num ==`, rewritten
// `Num !=`, `Rel !=`, `Vec []`, `Ptr ->`) has its exact resolved function via
// `callee_of`; a built-in operator (`bool &&`, `int ==`, `!bool`, `Q* ->`) has
// none (null `info`); `operator_of` reports the written operator in every case
// (kills R4, R5, verifies W3).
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

consteval std::string callee_str(info expr) {
  info c = callee_of(expr);
  return c ? display_string_of(c) : std::string("builtin");
}

consteval void transform() {
  info fn = declarations_of(lookup("check")[0])[0];
  for (info b : nodes_of(syntax::binary, fn)) {
    report(severity::note,
           std::string("binary ") + source_text_of(extent_of(b)) +
               " op=" + op_name(operator_of(b)) +
               " callee=" + callee_str(b));
  }
  for (info u : nodes_of(syntax::unary, fn)) {
    report(severity::note,
           std::string("unary ") + source_text_of(extent_of(u)) +
               " op=" + op_name(operator_of(u)) +
               " callee=" + callee_str(u));
  }
  for (info sub : nodes_of(syntax::subscript, fn)) {
    info obj = child_of(sub, part::object);
    auto args = children_of(sub, part::arguments);
    report(severity::note,
           std::string("subscript ") + source_text_of(extent_of(sub)) +
               " obj=" + (obj ? source_text_of(extent_of(obj)) : std::string("null")) +
               " arg0=" + (args.empty() ? std::string("none") : source_text_of(extent_of(args[0]))) +
               " callee=" + callee_str(sub));
  }
  for (info ma : nodes_of(syntax::member_access, fn)) {
    info obj = child_of(ma, part::object);
    report(severity::note,
           std::string("member ") + source_text_of(extent_of(ma)) +
               " obj=" + (obj ? source_text_of(extent_of(obj)) : std::string("null")) +
               " callee=" + callee_str(ma));
  }
}
