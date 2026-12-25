// spec: §6.9 "Cost", §7.6 rule 6
// counters: api.host_calls, api.trees_built
// One host call per question, whatever the unit holds, a second for a list of
// more than 16; and one tree per run. Here: 1 for
// `nodes_of(function_declaration)`, 5 for each node walked, 2 for
// `nodes_of(literal)`, whose answer has 20, 1 for the report. The report says
// how many nodes there are.
#include <slip/meta.h>

using namespace slip;

consteval int walk(info n) {
  int nodes = 1;
  bool node = syntax_of(n) != syntax::none && (part_of(n) == part::none) == !parent_node_of(n);
  if (!node || !extent_of(n)) return -1000;
  for (info c : children_of(n)) nodes += walk(c);
  return nodes;
}

consteval void transform() {
  int nodes = 0;
  for (info f : nodes_of(syntax::function_declaration)) nodes += walk(f);
  std::size_t literals = nodes_of(syntax::literal).size();
  report(severity::note, std::string("nodes: ") + static_cast<char>('0' + nodes / 10) +
                             static_cast<char>('0' + nodes % 10) + (literals == 20 ? ", 20 literals" : "?"));
}
