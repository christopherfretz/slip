// spec: §6.9 rule 1; §6.7 rule 8
#include <slip/meta.h>

using namespace slip;

consteval void transform() {
  std::vector<info> calls = calls_to(lookup("f")[0]);
  for (info c : calls) report(severity::note, "calls_to: " + source_text_of(extent_of(c)));
  for (info c : nodes_of(syntax::call)) {
    bool known = false;
    for (info k : calls) known = known || k == c;
    if (!known) report(severity::note, "only a node: " + source_text_of(extent_of(c)));
  }
}
