#include "../scratch/slip/meta.h"
using namespace slip;
// bool parameter `fill` of draw(...) becomes enum class Fill { no, yes }.
consteval void map_bool_to_enum(info draw, unsigned idx) {
  info ns = parent_of(draw);
  info e  = prospective(ns, "Fill");             // new type
  info n  = prospective(e, "no");                // enumerators: a prospective in a prospective scope (gap?)
  info y  = prospective(e, "yes");
  group g = group_of(draw, "bool-to-enum");
  require(g, examined(draw));                    // every TU that sees draw has run
  expect_created(e, "replaces bool parameter");
  // the declaration, before the first declaration of draw
  insert(before(declarations_of(draw)[0]),
         declaration<"enum class ${e:name} { ${n:name}, ${y:name} };">(declare(e), declare(n), declare(y)),
         {.atomic = g});
  // every declaration: the written parameter type
  for (info d : declarations_of(draw)) {
    info p = parameters_of(d)[idx];
    info t = child_of(p, part::type);            // written type as node (KR13)
    replace(t, spell(e), {.atomic = g});
  }
  // every call: true/false literal -> Fill::yes/no
  for (info c : calls_to(draw)) {
    info a = arguments_as_written(c)[idx];
    value v = constant_value_of(a);
    if (syntax_of(a) != syntax::literal || !is_boolean(v)) { refuse(a, "not a bool literal"); continue; }
    replace(a, spell(as_boolean(v) ? y : n), {.atomic = g});
  }
  for (info r : references_to(draw))
    if (!is_call(parent_node_of(r))) refuse(r, "address taken: type of draw changes");
}
