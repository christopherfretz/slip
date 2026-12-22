// spec: §6.9 rule 8, row 4
// GAP 7: a member template defined out of its class template has two heads
// and is one `template_declaration`: its extent starts at the first
// `template`, `template_parameters` are the innermost head's, and the outer
// head's `T` is in no node. The `inner` of the function has no extent (gap
// 5), the class's is exact. PROVISIONAL.
#include <slip/meta.h>

using namespace slip;

#define N(x) case E::x: return #x;
consteval std::string name(syntax s) {
  using E = syntax;
  switch (s) {
   N(none) N(name) N(member_access) N(call) N(construction) N(literal) N(unary)
    N(binary) N(assignment) N(conditional) N(cast) N(subscript) N(lambda)
    N(parenthesized) N(braced_list) N(new_expression) N(delete_expression)
    N(this_expression) N(throw_expression) N(size_query) N(other_expression)
    N(compound) N(if_statement) N(switch_statement) N(case_label)
    N(while_statement) N(do_statement) N(for_statement) N(range_for_statement)
    N(return_statement) N(break_statement) N(continue_statement)
    N(goto_statement) N(label) N(expression_statement)
    N(declaration_statement) N(try_block) N(handler) N(null_statement)
    N(other_statement) N(namespace_definition) N(function_declaration)
    N(variable_declaration) N(member_declaration) N(class_definition)
    N(enum_definition) N(alias_declaration) N(using_declaration)
    N(using_directive) N(namespace_alias) N(template_declaration)
    N(parameter_declaration) N(enumerator) N(other_declaration)
    N(member_initializer) N(base_specifier) N(capture) N(template_argument)
    N(attribute)
    default: return "unknown";
  }
}
consteval std::string name(part p) {
  using E = part;
  switch (p) {
   N(none) N(condition) N(then_branch) N(else_branch) N(body) N(init)
    N(increment) N(callee) N(object) N(left) N(right) N(operand)
    N(initializer) N(inner) N(variable) N(arguments) N(parameters)
    N(statements) N(members) N(bases) N(member_initializers) N(enumerators)
    N(captures) N(template_arguments) N(template_parameters) N(declarators)
    N(attributes) N(handlers)
    default: return "unknown";
  }
}

// The nodes of `n` in tree order, a report each, numbered because reports
// are sorted: its part, its syntax and its bytes, or `-` without an extent.
consteval void show(info n, int& i, std::string indent = "") {
  std::string at{static_cast<char>('0' + i / 100), static_cast<char>('0' + i / 10 % 10),
                 static_cast<char>('0' + i % 10)};
  ++i;
  range r = extent_of(n);
  report(severity::note, at + indent + " " + name(part_of(n)) + " " + name(syntax_of(n)) + " " +
                             (r ? source_text_of(r) : "-") + (is_editable(n) ? "" : " (not editable)"));
  for (info c : children_of(n)) show(c, i, indent + "  ");
}

// The declarations of the unit's own scope.
consteval void transform() {
  int i = 0;
  for (unsigned s = 1; s != 100; ++s)
    for (info n : nodes_of(static_cast<syntax>(s)))
      if (!parent_node_of(n)) show(n, i);
}
