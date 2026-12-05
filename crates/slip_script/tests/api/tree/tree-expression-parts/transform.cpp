// spec: §6.9
// Expression syntaxes and their parts: call, member_access (with part::object
// on the receiver of `box.method(1)`), construction, unary, binary,
// assignment, conditional, cast, subscript, parenthesized, braced_list,
// new_expression, delete_expression, this_expression, throw_expression,
// size_query, lambda, and implicit-this member `val` as `syntax::name`.
#include <slip/meta.h>

using namespace slip;

constexpr std::string dec(std::size_t n) {
  if (n == 0) return "0";
  std::string s;
  for (; n > 0; n /= 10) s.insert(s.begin(), static_cast<char>('0' + (n % 10)));
  return s;
}

consteval std::string txt(info n) {
  range r = extent_of(n);
  return r ? source_text_of(r) : "<null>";
}

consteval void transform() {
  info fn = declarations_of(lookup("expressions")[0])[0];

  // Member call `box.method(1)`: callee is member_access, whose object has part::object.
  for (info c : nodes_of(syntax::call, fn)) {
    info callee = child_of(c, part::callee);
    auto args = children_of(c, part::arguments);
    if (syntax_of(callee) == syntax::member_access) {
      info obj = child_of(callee, part::object);
      info nm = child_of(callee, part::name);
      report(severity::note,
             "member_call: " + txt(c) + " obj=" + txt(obj) +
                 (part_of(obj) == part::object ? "(object)" : "(wrong-part)") +
                 " name=" + identifier_of(nm) + " args=" + dec(args.size()));
    } else {
      report(severity::note,
             "call: " + txt(c) + " callee=" + txt(callee) +
                 " args=" + dec(args.size()));
    }
  }

  for (info x : nodes_of(syntax::construction, fn)) {
    report(severity::note,
           "construction: " + txt(x) +
               " args=" + dec(children_of(x, part::arguments).size()));
  }

  for (info x : nodes_of(syntax::unary, fn)) {
    const char* oname = operator_of(x) == op::logical_not   ? "!"
                        : operator_of(x) == op::address_of  ? "&"
                        : operator_of(x) == op::dereference ? "*"
                                                            : "other";
    report(severity::note,
           std::string("unary(") + oname + "): " + txt(x) +
               " opnd=" + txt(child_of(x, part::operand)));
  }

  for (info x : nodes_of(syntax::assignment, fn)) {
    const char* oname = operator_of(x) == op::assign ? "=" : "compound";
    report(severity::note,
           std::string("assign(") + oname + "): " + txt(child_of(x, part::left)) + " , " +
               txt(child_of(x, part::right)));
  }

  for (info x : nodes_of(syntax::conditional, fn)) {
    report(severity::note,
           "cond: " + txt(child_of(x, part::condition)) + " ? " +
               txt(child_of(x, part::then_branch)) + " : " +
               txt(child_of(x, part::else_branch)));
  }

  for (info x : nodes_of(syntax::cast, fn)) {
    report(severity::note, "cast: " + txt(x) + " opnd=" + txt(child_of(x, part::operand)));
  }

  for (info x : nodes_of(syntax::subscript, fn)) {
    report(severity::note,
           "subscript: obj=" + txt(child_of(x, part::object)) +
               " idx=" + txt(children_of(x, part::arguments)[0]));
  }

  for (info x : nodes_of(syntax::braced_list, fn)) {
    report(severity::note,
           "braced: " + txt(x) +
               " elems=" + dec(children_of(x, part::arguments).size()));
  }

  for (info x : nodes_of(syntax::new_expression, fn)) {
    report(severity::note,
           "new: " + txt(x) + " init=" + txt(child_of(x, part::initializer)));
  }

  for (info x : nodes_of(syntax::delete_expression, fn)) {
    report(severity::note, "delete: opnd=" + txt(child_of(x, part::operand)));
  }

  for (info x : nodes_of(syntax::size_query, fn)) {
    report(severity::note, "sizeof: opnd=" + txt(child_of(x, part::operand)));
  }

  for (info x : nodes_of(syntax::throw_expression, fn)) {
    report(severity::note, "throw: opnd=" + txt(child_of(x, part::operand)));
  }

  for (info x : nodes_of(syntax::lambda, fn)) {
    report(severity::note,
           "lambda: caps=" + dec(children_of(x, part::captures).size()) +
               " params=" + dec(children_of(x, part::parameters).size()) +
               " stmts=" + dec(children_of(x, part::statements).size()));
  }

  // Implicit `this` member access is `syntax::name`, not `member_access`.
  info impl_m = declarations_of(lookup("Box::implicit_member")[0])[0];
  report(severity::note,
         "implicit_member: member_access=" +
             dec(nodes_of(syntax::member_access, impl_m).size()) +
             " names=" + dec(nodes_of(syntax::name, impl_m).size()));

  // Explicit `this` is `syntax::this_expression`.
  info self_m = declarations_of(lookup("Box::self_ptr")[0])[0];
  report(severity::note,
         "self_ptr: this=" + dec(nodes_of(syntax::this_expression, self_m).size()));
}
