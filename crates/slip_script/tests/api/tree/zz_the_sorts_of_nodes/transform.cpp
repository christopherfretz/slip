// spec: §6.1 rule 2; §6.9
// Exactly one of the six sort predicates is true of a live `info`.
#include <slip/meta.h>

using namespace slip;

consteval std::string sorts(info i) {
  std::string s;
  if (is_entity(i)) s += " entity";
  if (is_declaration(i)) s += " declaration";
  if (is_reference(i)) s += " reference";
  if (is_expression(i)) s += " expression";
  if (is_statement(i)) s += " statement";
  if (is_clause(i)) s += " clause";
  return s;
}

consteval void transform() {
  info f = lookup("f")[0];
  report(severity::note, "f:" + sorts(f));
  report(severity::note, "a null info:" + sorts(info{}));
  report(severity::note, "a reference:" + sorts(references_to(lookup("n")[0])[0]));
  for (syntax s : {syntax::name, syntax::return_statement, syntax::compound, syntax::function_declaration,
                   syntax::parameter_declaration, syntax::member_initializer, syntax::base_specifier,
                   syntax::capture, syntax::template_argument, syntax::attribute})
    for (info n : nodes_of(s))
      if (range r = extent_of(n)) report(severity::note, source_text_of(r) + ":" + sorts(n));
}
