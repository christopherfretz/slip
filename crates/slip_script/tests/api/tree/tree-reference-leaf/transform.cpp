// spec: §6.9 rule 5
// References are leaves: `syntax_of(r) == syntax::none`, `children_of(r)` is
// empty, `child_of(r, singular)` is null, `children_of(r, list)` is empty
// (W11), and each reference has a valid parent and part (`part::name` or
// `part::specifiers`).
#include <slip/meta.h>

using namespace slip;

consteval const char* part_name(part p) {
  if (p == part::name) return "name";
  if (p == part::specifiers) return "specifiers";
  return "other";
}

consteval const char* syntax_name(syntax s) {
  switch (s) {
    case syntax::none: return "none";
    case syntax::name: return "name";
    case syntax::member_access: return "member_access";
    case syntax::variable_declaration: return "variable_declaration";
    case syntax::parameter_declaration: return "parameter_declaration";
    default: return "other";
  }
}

consteval void check_ref(std::string_view label, info r) {
  bool is_leaf = syntax_of(r) == syntax::none && children_of(r).empty();
  bool absent_parts = !child_of(r, part::name) && children_of(r, part::specifiers).empty();
  info p = parent_node_of(r);
  report(severity::note,
         std::string(label) + ": leaf=" + (is_leaf ? "yes" : "no") +
             " empty_parts=" + (absent_parts ? "yes" : "no") +
             " parent=" + syntax_name(syntax_of(p)) +
             " part=" + part_name(part_of(r)));
}

consteval void transform() {
  check_ref("val", references_to(lookup("ns::val")[0])[0]);
  check_ref("ns", references_to(lookup("ns")[0])[0]);
  check_ref("field", references_to(lookup("Item::field")[0])[0]);
  for (info r : references_to(lookup("Item")[0])) {
    check_ref("Item", r);
  }
}
