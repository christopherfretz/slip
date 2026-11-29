// spec: §5.6 rule 5
// Wide and unsigned integers: unsigned long long with top bit set and
// unsigned __int128: is_integer is true, == is exact, as_integer throws
// limit_exceeded.
#include <slip/meta.h>

using namespace slip;

consteval void say(bool b, std::string_view what) {
  report(severity::note, std::string(b ? "yes: " : "no: ") + std::string(what));
}

consteval bool throws_limit(value v) {
  try {
    (void)as_integer(v);
    return false;
  } catch (const error& e) {
    return e.code() == errc::limit_exceeded;
  }
}

consteval void transform() {
  auto u64 = calls_to(lookup("sink_u64")[0]);
  value top1 = constant_value_of(arguments_as_written(u64[0])[0]);
  value top2 = constant_value_of(arguments_as_written(u64[1])[0]);
  value max = constant_value_of(arguments_as_written(u64[2])[0]);

  auto i64 = calls_to(lookup("sink_i64")[0]);
  value neg1 = constant_value_of(arguments_as_written(i64[0])[0]);

  say(is_integer(top1) && top1 == top2, "1ull<<63 is integer and equal");
  say(top1 != max, "1ull<<63 != ~0ull");
  say(throws_limit(top1), "as_integer(1ull<<63) throws limit_exceeded");
  say(is_integer(max) && max != neg1 && max != constant(-1LL), "~0ull != -1LL");
  say(throws_limit(max), "as_integer(~0ull) throws limit_exceeded");

  auto u128 = calls_to(lookup("sink_u128")[0]);
  value b1 = constant_value_of(arguments_as_written(u128[0])[0]);
  value b2 = constant_value_of(arguments_as_written(u128[1])[0]);
  value b3 = constant_value_of(arguments_as_written(u128[2])[0]);
  say(is_integer(b1) && b1 == b2, "u128 equal");
  say(b1 != b3, "u128 distinct");
  say(throws_limit(b1), "as_integer(u128) throws limit_exceeded");
}
