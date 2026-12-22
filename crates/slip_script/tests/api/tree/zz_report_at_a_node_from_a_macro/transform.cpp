// spec: §7.4 rule 3
// A report at a statement or a clause that has no extent goes to the macro
// invocation it came from.
#include <slip/meta.h>

using namespace slip;

consteval void transform() {
  for (syntax s : {syntax::compound, syntax::return_statement, syntax::attribute})
    for (info n : nodes_of(s))
      report(n, severity::note, extent_of(n) ? "with an extent" : "without an extent");
}
