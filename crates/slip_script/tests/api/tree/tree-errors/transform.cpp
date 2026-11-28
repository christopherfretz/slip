// spec: §6.9 rule 10

// Wrong sort (`wrong_kind`), null handle (`invalid_handle`), and a
// part the syntax does not have or list/singular mismatch (`invalid_argument`)
// MUST fail, never returning null/empty that could be read as "absent".
#include <slip/meta.h>

using namespace slip;

consteval const char* code_name(errc c) {
  switch (c) {
    case errc::invalid_handle: return "invalid_handle";
    case errc::wrong_kind: return "wrong_kind";
    case errc::invalid_argument: return "invalid_argument";
    default: return "other";
  }
}

#define CHECK_ERR(label, expr)                               \
  do {                                                       \
    try {                                                    \
      (void)(expr);                                          \
      report(severity::note, std::string(label) + ": ok");   \
    } catch (const error& e) {                               \
      report(severity::note,                                 \
             std::string(label) + ": " + code_name(e.code())); \
    }                                                        \
  } while (false)

consteval void transform() {
  info fn_ent = lookup("f")[0];
  info fn_decl = declarations_of(fn_ent)[0];
  info ref = references_to(fn_ent)[0];
  info call = calls_to(fn_ent)[0];
  info lit = nodes_of(syntax::literal, fn_decl)[0];
  info bin = nodes_of(syntax::binary, fn_decl)[0];

  // Null handles.
  CHECK_ERR("null syntax_of", syntax_of(info{}));
  CHECK_ERR("null operator_of", operator_of(info{}));
  CHECK_ERR("null parent_node_of", parent_node_of(info{}));
  CHECK_ERR("null part_of", part_of(info{}));
  CHECK_ERR("null child_of", child_of(info{}, part::operand));
  CHECK_ERR("null children_of_part", children_of(info{}, part::arguments));
  CHECK_ERR("null children_of", children_of(info{}));
  CHECK_ERR("null enclosing_decl", enclosing_declaration_of(info{}));

  // Wrong sort (entity where node required; non-expression for operator_of).
  CHECK_ERR("entity syntax_of", syntax_of(fn_ent));
  CHECK_ERR("entity parent_node_of", parent_node_of(fn_ent));
  CHECK_ERR("entity part_of", part_of(fn_ent));
  CHECK_ERR("entity child_of", child_of(fn_ent, part::body));
  CHECK_ERR("entity children_of_part", children_of(fn_ent, part::parameters));
  CHECK_ERR("entity children_of", children_of(fn_ent));
  CHECK_ERR("entity nodes_of", nodes_of(syntax::call, fn_ent));
  CHECK_ERR("entity enclosing_decl", enclosing_declaration_of(fn_ent));
  CHECK_ERR("decl operator_of", operator_of(fn_decl));
  CHECK_ERR("ref operator_of", operator_of(ref));

  // Invalid parts / list-singular mismatch / unknown enum values.
  CHECK_ERR("lit child_of operand", child_of(lit, part::operand));
  CHECK_ERR("bin child_of operand", child_of(bin, part::operand));
  CHECK_ERR("call child_of arguments", child_of(call, part::arguments));
  CHECK_ERR("bin children_of left", children_of(bin, part::left));
  CHECK_ERR("call child_of none", child_of(call, part::none));
  CHECK_ERR("call children_of none", children_of(call, part::none));
  CHECK_ERR("call child_of 999", child_of(call, static_cast<part>(999)));
  CHECK_ERR("nodes_of none", nodes_of(syntax::none));
  CHECK_ERR("nodes_of 999", nodes_of(static_cast<syntax>(999)));
  CHECK_ERR("ref child_of name", child_of(ref, part::name));
  CHECK_ERR("ref children_of specifiers", children_of(ref, part::specifiers));
}
