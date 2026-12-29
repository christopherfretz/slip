// spec: §7.6 rule 6
// counters: api.trees_built
// A run that asks nothing of the written tree builds none: `api.trees_built`
// is not among its counters.
#include <slip/meta.h>

using namespace slip;

consteval void transform() {
  info call = calls_to(lookup("f")[0])[0];
  report(call, severity::note, source_text_of(extent_of(call)));
}
