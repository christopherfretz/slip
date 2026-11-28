// spec: §6.9 rule 11
// counters: api.tree_built

// A transform that makes no tree query never builds the parent map
// (`api.tree_built == 0`).
#include <slip/meta.h>

using namespace slip;

constexpr std::string dec(std::size_t n) {
  if (n == 0) return "0";
  std::string s;
  for (; n > 0; n /= 10) s.insert(s.begin(), static_cast<char>('0' + (n % 10)));
  return s;
}

consteval void transform() {
  info f = lookup("f")[0];
  auto decls = declarations_of(f);
  auto refs = references_to(f);
  auto calls = calls_to(f);
  info c = calls[0];
  info callee = callee_of(c);
  auto args = arguments_as_written(c);
  report(severity::note,
         identifier_of(callee) + " decls=" + dec(decls.size()) +
             " refs=" + dec(refs.size()) +
             " args=" + dec(args.size()) +
             " text=" + source_text_of(extent_of(c)));
}
