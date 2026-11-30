// spec: §6.9
#include <slip/meta.h>
using namespace slip;
consteval void transform() {
  for (info c : calls_to(lookup("f")[0])) {
    info p = parent_node_of(c);
    info d = enclosing_declaration_of(c);
    report(severity::note, "call " + source_text_of(extent_of(c)) + " syntax_is_none=" + (syntax_of(c) == syntax::none ? "yes" : "no") +
                               " parent=" + (p ? "yes" : "null") + " enclosing=" + (d ? identifier_of(d) : std::string("null")));
  }
}
