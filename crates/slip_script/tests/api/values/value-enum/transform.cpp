// spec: §5.6
// Unscoped, scoped, signed, unsigned, and wide enumerations.
#include <slip/meta.h>

using namespace slip;

consteval void say(bool b, std::string_view what) {
  report(severity::note, std::string(b ? "yes: " : "no: ") + std::string(what));
}

consteval void transform() {
  auto c = calls_to(lookup("sink_c")[0]);
  value c0 = constant_value_of(arguments_as_written(c[0])[0]);
  value c1 = constant_value_of(arguments_as_written(c[1])[0]);
  value c2 = constant_value_of(arguments_as_written(c[2])[0]);
  say(is_integer(c0) && as_integer(c0) == 0, "Red == 0");
  say(is_integer(c1) && as_integer(c1) == 7, "Green == 7");
  say(is_integer(c2) && as_integer(c2) == -3, "Neg == -3");

  auto m = calls_to(lookup("sink_m")[0]);
  value m0 = constant_value_of(arguments_as_written(m[0])[0]);
  value m1 = constant_value_of(arguments_as_written(m[1])[0]);
  say(is_integer(m0) && as_integer(m0) == 1, "Mode::Fast == 1");
  say(is_integer(m1) && as_integer(m1) == 4294967295LL, "Mode::Big == 0xffffffffu");

  auto w = calls_to(lookup("sink_w")[0]);
  value w0 = constant_value_of(arguments_as_written(w[0])[0]);
  value w1 = constant_value_of(arguments_as_written(w[1])[0]);
  say(is_integer(w0) && w0 == w1, "Wide::Top is integer and equal to itself");
  say(w0 != constant(-9223372036854775807LL - 1), "Wide::Top != LLONG_MIN");
  try {
    (void)as_integer(w0);
    say(false, "as_integer(Wide::Top) throws limit_exceeded");
  } catch (const error& e) {
    say(e.code() == errc::limit_exceeded, "as_integer(Wide::Top) throws limit_exceeded");
  }
}
