// spec: §6.6 rule 1; §7.4 rule 3; §6.9
// A declaration the tree returns has its name as its place, and the name can
// be replaced: also of a template's parameter, and of what a template holds.
#include <slip/meta.h>

using namespace slip;

consteval void transform() {
  for (syntax s : {syntax::function_declaration, syntax::variable_declaration, syntax::class_definition,
                   syntax::template_declaration, syntax::parameter_declaration})
    for (info n : nodes_of(s)) {
      range r = name_range_of(n);
      report(n, severity::note, r ? source_text_of(r) : "-");
      if (r && is_editable(r)) replace(r, identifier("zz"));
    }
}
