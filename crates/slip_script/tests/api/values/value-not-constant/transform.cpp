// spec: §6.9 rule 1
// Non-constant expressions return null (never zero).
#include <slip/meta.h>

using namespace slip;

consteval void say(bool b, std::string_view what) {
  report(severity::note, std::string(b ? "yes: " : "no: ") + std::string(what));
}

consteval std::string idx(std::size_t n) {
  std::string s;
  s.push_back(static_cast<char>('0' + n));
  return s;
}

consteval void transform() {
  auto calls = calls_to(lookup("sink")[0]);
  say(calls.size() == 4, "four non-constant calls");
  for (std::size_t i = 0; i < calls.size(); ++i) {
    value v = constant_value_of(arguments_as_written(calls[i])[0]);
    bool ok = !static_cast<bool>(v) && (v == value{}) && !is_boolean(v) && !is_integer(v) &&
              !is_string(v) && !(v == constant(0LL));
    say(ok, "call " + idx(i) + " is null");
  }
}
