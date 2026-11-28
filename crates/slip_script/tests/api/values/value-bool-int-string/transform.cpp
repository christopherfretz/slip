// spec: §5.6
// Boolean, integer, and string values (including embedded NUL bytes).
#include <slip/meta.h>

#if !defined(__slip_lib_meta_values) || __slip_lib_meta_values < 202611L
#error "__slip_lib_meta_values must be defined"
#endif

using namespace slip;

consteval void say(bool b, std::string_view what) {
  report(severity::note, std::string(b ? "yes: " : "no: ") + std::string(what));
}

consteval void transform() {
  // Booleans.
  auto bcalls = calls_to(lookup("sink_b")[0]);
  value b0 = constant_value_of(arguments_as_written(bcalls[0])[0]);
  value b1 = constant_value_of(arguments_as_written(bcalls[1])[0]);
  value b2 = constant_value_of(arguments_as_written(bcalls[2])[0]);
  say(static_cast<bool>(b0) && is_boolean(b0) && as_boolean(b0) == true, "true");
  say(static_cast<bool>(b1) && is_boolean(b1) && as_boolean(b1) == false, "false");
  say(static_cast<bool>(b2) && is_boolean(b2) && as_boolean(b2) == true, "2 < 5");
  say(b0 == constant(true) && b1 == constant(false), "constant(bool) matches");

  // Integers.
  auto icalls = calls_to(lookup("sink_i")[0]);
  value i0 = constant_value_of(arguments_as_written(icalls[0])[0]);
  value i1 = constant_value_of(arguments_as_written(icalls[1])[0]);
  value i2 = constant_value_of(arguments_as_written(icalls[2])[0]);
  value i3 = constant_value_of(arguments_as_written(icalls[3])[0]);
  value i4 = constant_value_of(arguments_as_written(icalls[4])[0]);
  say(is_integer(i0) && as_integer(i0) == 0, "0");
  say(is_integer(i1) && as_integer(i1) == -42, "-42");
  say(is_integer(i2) && as_integer(i2) == 123, "100 + 23");
  constexpr long long kMin = -9223372036854775807LL - 1;
  constexpr long long kMax = 9223372036854775807LL;
  say(is_integer(i3) && as_integer(i3) == kMin && i3 == constant(kMin), "LLONG_MIN");
  say(is_integer(i4) && as_integer(i4) == kMax && i4 == constant(kMax), "LLONG_MAX");

  // Strings (including embedded NUL bytes).
  auto scalls = calls_to(lookup("sink_s")[0]);
  value s0 = constant_value_of(arguments_as_written(scalls[0])[0]);
  value s1 = constant_value_of(arguments_as_written(scalls[1])[0]);
  value s2 = constant_value_of(arguments_as_written(scalls[2])[0]);
  value s3 = constant_value_of(arguments_as_written(scalls[3])[0]);
  say(is_string(s0) && as_string(s0) == "hello", "hello");
  say(is_string(s1) && as_string(s1).empty(), "empty string");
  std::string nul_lit = as_string(s2);
  say(is_string(s2) && nul_lit.size() == 3 && nul_lit[0] == 'a' && nul_lit[1] == '\0' &&
          nul_lit[2] == 'b',
      "string literal with embedded NUL");
  say(s2 == constant(std::string_view("a\0b", 3)), "constant(string_view) with embedded NUL");
  std::string nul_arr = as_string(s3);
  say(is_string(s3) && nul_arr.size() == 3 && nul_arr[0] == 'x' && nul_arr[1] == '\0' &&
          nul_arr[2] == 'y',
      "constexpr char array with embedded NUL");
}
