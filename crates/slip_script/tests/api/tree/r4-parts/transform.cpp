// spec: §6.9 rule 4
// The parts of a node: absent is null or empty, a part a node may have
// several of has no `child_of` even when there is one, an operator's operands
// are `left` and `right` whether it is overloaded or not, and
// `children_of(n)` is in source order where the parts are not.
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


consteval std::string text_of(info n) { return n ? source_text_of(extent_of(n)) : "null"; }

consteval void transform() {
  std::vector<info> ifs = nodes_of(syntax::if_statement);
  report(severity::note, "else of the first if: " + text_of(child_of(ifs[0], part::else_branch)));
  report(severity::note, "else of the second if: " + text_of(child_of(ifs[1], part::else_branch)));
  info call = nodes_of(syntax::call)[0];
  report(severity::note, "child_of(call, arguments): " + text_of(child_of(call, part::arguments)));
  report(severity::note, "children_of(call, arguments)[0]: " + text_of(children_of(call, part::arguments)[0]));
  report(severity::note, std::string("children_of(call, body): ") + (children_of(call, part::body).empty() ? "empty" : "not empty"));
  for (info b : nodes_of(syntax::binary))
    report(severity::note, text_of(b) + ": left " + text_of(child_of(b, part::left)) + ", right " + text_of(child_of(b, part::right)));
  std::string parts;
  for (info c : children_of(nodes_of(syntax::do_statement)[0])) parts += " " + name(part_of(c));
  report(severity::note, "parts of a do statement:" + parts);
}
