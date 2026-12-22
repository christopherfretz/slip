// spec: §6.9 rule 1
// One expression is one `info`, whichever function returns it: a call from
// `calls_to` and as a node, an argument from `arguments_as_written` and as a
// child, a callee through its reference and as a child, a declaration from
// `declarations_of` and as a node.
#include <slip/meta.h>

using namespace slip;

consteval void check(bool ok, std::string_view what) {
  report(severity::note, std::string(what) + (ok ? ": yes" : ": NO"));
}


consteval void transform() {
  info f = lookup("f")[0];
  info call = calls_to(f)[0];
  check(call == nodes_of(syntax::call)[0], "the call");
  check(syntax_of(call) == syntax::call, "its syntax");
  std::vector<info> written = arguments_as_written(call);
  check(written.size() == 2 && written == children_of(call, part::arguments), "its arguments");
  check(parent_node_of(written[1]) == call, "the parent of an argument");
  info callee = child_of(call, part::callee);
  check(parent_node_of(callee_reference_of(call)) == callee, "the node of its callee's reference");
  check(extent_of(callee_reference_of(call)) == extent_of(callee), "their extents");
  std::vector<info> functions = nodes_of(syntax::function_declaration);
  check(functions.size() == 2 && functions[0] == declarations_of(f)[0], "a declaration");
  check(entity_of(functions[0]) == f, "the entity it declares");
}
