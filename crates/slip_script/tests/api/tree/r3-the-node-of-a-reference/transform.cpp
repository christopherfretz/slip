// spec: §6.9 rule 3
// `parent_node_of` a reference is the `name` or `member_access` node that
// writes it, and null where the name is written in no node: a type, a
// qualifier, a base. A reference is no node: its syntax and its part are
// `none`, it has no children.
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


consteval void transform() {
  for (const char* e : {"f", "S", "S::m", "n"})
    for (info r : references_to(lookup(e)[0])) {
      info n = parent_node_of(r);
      bool none = syntax_of(r) == syntax::none && part_of(r) == part::none && children_of(r).empty();
      report(r, severity::note, std::string(e) + (none ? ": " : ": A NODE ") +
                                    (n ? name(syntax_of(n)) + " " + source_text_of(extent_of(n)) : "in no node"));
    }
}
