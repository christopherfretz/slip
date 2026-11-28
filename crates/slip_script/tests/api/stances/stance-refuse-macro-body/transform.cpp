// spec: §7.8 rule 5
// `refuse` on a node with a null extent from a macro body lands on the
// outermost invocation's name token (tier 2, `macro` = that invocation) with
// an attached review report; when no clean invocation exists (directive call),
// it falls back to `[0, 0)` of the main file (tier X) with an attached review
// report.
#include <slip/meta.h>

using namespace slip;

consteval void transform() {
  auto calls = calls_to(lookup("f")[0]);
  // Call 0: inside WRAP(a) -> outermost invocation name token `WRAP`.
  refuse(calls[0], "cannot handle macro body");
  // Call 1: spans a directive, not from a macro -> `[0, 0)` of main file.
  refuse(calls[1], "cannot handle directive call");
}
