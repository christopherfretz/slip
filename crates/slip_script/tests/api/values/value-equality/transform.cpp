// spec: §5.6 rule 6
// Equality of null, bool, integer, string, and opaque (float/struct) constants.
#include <slip/meta.h>

using namespace slip;

consteval void say(bool b, std::string_view what) {
  report(severity::note, std::string(b ? "yes: " : "no: ") + std::string(what));
}

consteval void transform() {
  say(value{} == value{}, "null == null");
  say(!(value{} == constant(false)), "null != false");
  say(constant(true) != constant(1LL), "true != 1");
  say(constant(false) != constant(0LL), "false != 0");

  auto ic = calls_to(lookup("sink_i")[0]);
  value i0 = constant_value_of(arguments_as_written(ic[0])[0]);
  value i1 = constant_value_of(arguments_as_written(ic[1])[0]);
  value i2 = constant_value_of(arguments_as_written(ic[2])[0]);
  say(i0 == i1 && i0 == constant(1LL) && i0 != i2, "integer equality");

  auto sc = calls_to(lookup("sink_s")[0]);
  value s0 = constant_value_of(arguments_as_written(sc[0])[0]);
  value s1 = constant_value_of(arguments_as_written(sc[1])[0]);
  value s2 = constant_value_of(arguments_as_written(sc[2])[0]);
  say(s0 == s1 && s0 == constant(std::string_view("hi")) && s0 != s2, "string equality");

  auto dc = calls_to(lookup("sink_d")[0]);
  value d0 = constant_value_of(arguments_as_written(dc[0])[0]);
  value d1 = constant_value_of(arguments_as_written(dc[1])[0]);
  value d2 = constant_value_of(arguments_as_written(dc[2])[0]);
  say(static_cast<bool>(d0) && !is_boolean(d0) && !is_integer(d0) && !is_string(d0),
      "double is opaque non-null");
  say(d0 == d1 && d0 != d2, "double equality");

  auto pc = calls_to(lookup("sink_p")[0]);
  value p0 = constant_value_of(arguments_as_written(pc[0])[0]);
  value p1 = constant_value_of(arguments_as_written(pc[1])[0]);
  value p2 = constant_value_of(arguments_as_written(pc[2])[0]);
  say(static_cast<bool>(p0) && !is_boolean(p0) && !is_integer(p0) && !is_string(p0),
      "struct is opaque non-null");
  say(p0 == p1 && p0 != p2 && p0 != d0, "struct equality");
}
