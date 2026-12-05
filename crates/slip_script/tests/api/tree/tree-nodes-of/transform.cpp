// spec: §6.9 rule 4
// `nodes_of(syntax)` and `nodes_of(syntax, within)` return nodes strictly in
// source order of first written token (outermost first on tie), including
// across constructor mem-initialisers written out of member order (`b(2), a(1)`),
// nested calls (`h(g(10), g(20))`), chained calls (`s.m1().m2(30)`), and
// unimplemented API-T2 syntaxes returning empty.
#include <slip/meta.h>

using namespace slip;

constexpr std::string dec(std::size_t n) {
  if (n == 0) return "0";
  std::string s;
  for (; n > 0; n /= 10) s.insert(s.begin(), static_cast<char>('0' + (n % 10)));
  return s;
}

consteval void transform() {
  // Unit-wide literals in source order: `2`, `1`, `10`, `20`, `30`.
  std::string lits;
  for (info n : nodes_of(syntax::literal)) {
    if (!lits.empty()) lits += ",";
    lits += source_text_of(extent_of(n));
  }
  report(severity::note, "all-literals: " + lits);

  // Scoped `nodes_of` inside `first_fn`: `h(g(10), g(20))`, `g(10)`, `g(20)`.
  info f1 = declarations_of(lookup("first_fn")[0])[0];
  std::string f1_calls;
  for (info c : nodes_of(syntax::call, f1)) {
    if (!f1_calls.empty()) f1_calls += " | ";
    f1_calls += source_text_of(extent_of(c));
  }
  report(severity::note, "first_fn calls: " + f1_calls);

  // Scoped `nodes_of` includes `within` itself when its syntax matches.
  info outer_call = nodes_of(syntax::call, f1)[0];
  report(severity::note,
         "self-included: " + dec(nodes_of(syntax::call, outer_call).size()));

  // Chained member calls: outermost `s.m1().m2(30)` before inner `s.m1()`.
  info f2 = declarations_of(lookup("second_fn")[0])[0];
  std::string f2_calls;
  for (info c : nodes_of(syntax::call, f2)) {
    if (!f2_calls.empty()) f2_calls += " | ";
    f2_calls += source_text_of(extent_of(c));
  }
  report(severity::note, "second_fn calls: " + f2_calls);

  // Later-package syntax enumerators compile and return empty.
  report(severity::note,
         "if_stmts=" + dec(nodes_of(syntax::if_statement).size()) +
             " clauses=" + dec(nodes_of(syntax::member_initializer).size()) +
             " types=" + dec(nodes_of(syntax::type_specifier).size()));
}
