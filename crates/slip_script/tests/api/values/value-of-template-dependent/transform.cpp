// spec: §6.9 rule 2
// Dependent expressions inside template patterns return null.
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
  say(calls.size() == 4, "four template-dependent calls");
  for (std::size_t i = 0; i < calls.size(); ++i) {
    value v = constant_value_of(arguments_as_written(calls[i])[0]);
    say(!static_cast<bool>(v) && v == value{}, "dependent arg " + idx(i) + " is null");
  }
}
