// spec: §6.9 rule 3
// counters: api.op.constant_value_of, api.const_evals
// Asking constant_value_of twice for the same expression evaluates once.
#include <slip/meta.h>

using namespace slip;

consteval void say(bool b, std::string_view what) {
  report(severity::note, std::string(b ? "yes: " : "no: ") + std::string(what));
}

consteval void transform() {
  info call = calls_to(lookup("sink")[0])[0];
  info arg = arguments_as_written(call)[0];
  value v1 = constant_value_of(arg);
  value v2 = constant_value_of(arg);
  say(is_integer(v1) && as_integer(v1) == 49, "first query == 49");
  say(v1 == v2 && as_integer(v2) == 49, "second query == 49");
}
