// spec: §6.9 rule 1
// A constexpr variable's initialiser keeps its own manifest mode: reading
// such a variable is not a call for the interim mode rule.
#include <slip/meta.h>

using namespace slip;

consteval void say(bool b, std::string_view what) {
  report(severity::note, std::string(b ? "yes: " : "no: ") + std::string(what));
}

consteval void transform() {
  auto bcalls = calls_to(lookup("sink_b")[0]);
  value vb = constant_value_of(arguments_as_written(bcalls[0])[0]);
  say(is_boolean(vb) && as_boolean(vb) == true, "kWasConst == true");

  auto icalls = calls_to(lookup("sink_i")[0]);
  value vi0 = constant_value_of(arguments_as_written(icalls[0])[0]);
  value vi1 = constant_value_of(arguments_as_written(icalls[1])[0]);
  say(is_integer(vi0) && as_integer(vi0) == 100, "kPicked == 100");
  say(is_integer(vi1) && as_integer(vi1) == 101, "kPicked + 1 == 101");
}
