// spec: §6.9 rule 4
// Inside a template the answer is for the template as written: what depends on
// a parameter may have side effects (an operator may be anyone's, a copy may
// do anything), what does not is judged as elsewhere.
#include <slip/meta.h>

using namespace slip;

consteval void transform() {
  for (info call : calls_to(lookup("take")[0]))
    for (info x : arguments_as_written(call))
      report(x, severity::note, has_side_effects(x) ? "may have side effects" : "none");
}
