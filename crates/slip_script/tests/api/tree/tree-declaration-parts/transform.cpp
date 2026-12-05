// spec: §6.9
// Declaration syntaxes, their parts, null `entity_of` on non-entity
// declarations (`using namespace`, `static_assert`), and
// `enclosing_declaration_of`.
#include <slip/meta.h>

using namespace slip;

constexpr std::string dec(std::size_t n) {
  if (n == 0) return "0";
  std::string s;
  for (; n > 0; n /= 10) s.insert(s.begin(), static_cast<char>('0' + (n % 10)));
  return s;
}

consteval void transform() {
  info ns = nodes_of(syntax::namespace_definition)[0];
  report(severity::note,
         "namespace " + identifier_of(ns) +
             " members=" + dec(children_of(ns, part::members).size()) +
             " parent=" + (parent_node_of(ns) ? "some" : "null"));

  info cls = nodes_of(syntax::class_definition)[0];
  report(severity::note,
         "class " + identifier_of(cls) +
             " members=" + dec(children_of(cls, part::members).size()) +
             " enclosing=" + identifier_of(enclosing_declaration_of(cls)));

  info ctor = nodes_of(syntax::function_declaration, cls)[0];
  auto params = children_of(ctor, part::parameters);
  info param0 = params[0];
  report(severity::note,
         "ctor params=" + dec(params.size()) +
             " param0=" + identifier_of(param0) +
             " param0_init=" + source_text_of(extent_of(child_of(param0, part::initializer))) +
             " mem_inits=" + dec(children_of(ctor, part::member_initializers).size()));

  // Check enclosing_declaration_of chain from expression inside `local = x + 1`.
  info bin = nodes_of(syntax::binary, ctor)[0];
  info d1 = enclosing_declaration_of(bin);
  info d2 = enclosing_declaration_of(d1);
  info d3 = enclosing_declaration_of(d2);
  info d4 = enclosing_declaration_of(d3);
  info d5 = enclosing_declaration_of(d4);
  report(severity::note,
         "chain: " + identifier_of(d1) + " -> ctor(" +
             (syntax_of(d2) == syntax::function_declaration ? "fn" : "other") + ") -> " +
             identifier_of(d3) + " -> " + identifier_of(d4) + " -> " +
             (d5 ? "non-null" : "null"));

  info enm = nodes_of(syntax::enum_definition)[0];
  auto enums = children_of(enm, part::enumerators);
  report(severity::note,
         "enum " + identifier_of(enm) +
             " enumerators=" + dec(enums.size()) +
             " first=" + identifier_of(enums[0]) + "=" +
             source_text_of(extent_of(child_of(enums[0], part::initializer))));

  report(severity::note,
         "aliases=" + dec(nodes_of(syntax::alias_declaration).size()));
  report(severity::note,
         "using_decl=" + dec(nodes_of(syntax::using_declaration).size()));

  auto udirs = nodes_of(syntax::using_directive);
  report(severity::note,
         "using_dir=" + dec(udirs.size()) +
             " entity=" + (entity_of(udirs[0]) ? "some" : "null"));

  report(severity::note,
         "ns_alias=" + dec(nodes_of(syntax::namespace_alias).size()));

  info tmpl = nodes_of(syntax::template_declaration)[0];
  info pat = child_of(tmpl, part::pattern);
  report(severity::note,
         "template " + identifier_of(tmpl) +
             " tparams=" + dec(children_of(tmpl, part::template_parameters).size()) +
             " pattern=" +
             (pat && syntax_of(pat) == syntax::function_declaration ? "fn" : "other") +
             " params=" + dec(children_of(pat, part::parameters).size()));

  auto others = nodes_of(syntax::other_declaration);
  report(severity::note,
         "static_assert=" + dec(others.size()) +
             " cond=" + source_text_of(extent_of(child_of(others[0], part::condition))) +
             " msg=" + source_text_of(extent_of(child_of(others[0], part::operand))) +
             " entity=" + (entity_of(others[0]) ? "some" : "null"));
}
