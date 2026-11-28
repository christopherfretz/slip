// spec: §6.9 rule 5
// Interim before KS5: constant_value_of returns null whenever the expression
// tests is_constant_evaluated / if consteval directly or transitively (two
// calls deep), or calls a function whose body is not visible; returns the
// value when all transitive visible bodies are mode-independent.
#include <slip/meta.h>

using namespace slip;

consteval void say(bool b, std::string_view what) {
  report(severity::note, std::string(b ? "yes: " : "no: ") + std::string(what));
}

consteval void transform() {
  auto bcalls = calls_to(lookup("sink_b")[0]);
  say(!constant_value_of(arguments_as_written(bcalls[0])[0]), "direct std::is_constant_evaluated is null");
  say(!constant_value_of(arguments_as_written(bcalls[1])[0]), "direct __builtin_is_constant_evaluated is null");
  say(!constant_value_of(arguments_as_written(bcalls[2])[0]), "1-deep is_constant_evaluated is null");
  say(!constant_value_of(arguments_as_written(bcalls[3])[0]), "2-deep is_constant_evaluated is null");

  auto icalls = calls_to(lookup("sink_i")[0]);
  say(!constant_value_of(arguments_as_written(icalls[0])[0]), "1-deep if consteval is null");
  say(!constant_value_of(arguments_as_written(icalls[1])[0]), "2-deep if consteval is null");
  say(!constant_value_of(arguments_as_written(icalls[2])[0]), "non-visible callee body is null");
  value ok = constant_value_of(arguments_as_written(icalls[3])[0]);
  say(is_integer(ok) && as_integer(ok) == 21, "mode-independent 2-deep call == 21");
}
