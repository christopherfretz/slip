// spec: §6.9 rule 4
// `has_side_effects` of a call: a call of a function declared `const` has
// none, but with the conversion function its value goes through, which nobody
// wrote, it may.
#include <slip/meta.h>

using namespace slip;

consteval void transform() {
  for (std::string_view name : {"k", "w", "plain"})
    for (info call : calls_to(lookup(name)[0]))
      report(call, severity::note, has_side_effects(call) ? "may have side effects" : "none");
}
