// spec: §6.9 rule 4
#include <slip/meta.h>
using namespace slip;
consteval void transform() {
  info t = nodes_of(syntax::template_declaration)[0];
  int i = 0;
  for (info c : children_of(t)) {
    ++i;
    report(severity::note, std::string("child#") + static_cast<char>('0' + i) + " part=" + std::string(part_of(c) == part::pattern ? "pattern" : part_of(c) == part::template_parameters ? "template_parameters" : "other") +
                               " name=" + identifier_of(c) + " at=" + source_text_of(name_range_of(c)));
  }
}
