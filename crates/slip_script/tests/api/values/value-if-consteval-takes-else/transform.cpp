// spec: §6.9 rule 1
// xfail: interim before KS5 (spec/api.md §6.9 rule 5): constant_value_of returns null where mode matters
// Run-time semantics: if consteval takes its else branch, if !consteval takes
// its then branch.
#include <slip/meta.h>

using namespace slip;

consteval std::string to_dec(long long n) {
  if (n == 0) return "0";
  bool neg = n < 0;
  unsigned long long u = neg ? static_cast<unsigned long long>(-(n + 1)) + 1 : static_cast<unsigned long long>(n);
  std::string rev;
  while (u > 0) {
    rev.push_back(static_cast<char>('0' + (u % 10)));
    u /= 10;
  }
  std::string out;
  if (neg) out.push_back('-');
  for (std::size_t i = rev.size(); i > 0; --i) out.push_back(rev[i - 1]);
  return out;
}

consteval void show(value v, std::string_view label) {
  std::string out = std::string(label) + ": ";
  if (!v) {
    out += "null";
  } else if (is_integer(v)) {
    out += to_dec(as_integer(v));
  } else {
    out += "other";
  }
  report(severity::note, out);
}

consteval void transform() {
  auto calls = calls_to(lookup("sink")[0]);
  show(constant_value_of(arguments_as_written(calls[0])[0]), "branch()");
  show(constant_value_of(arguments_as_written(calls[1])[0]), "not_ce()");
}
