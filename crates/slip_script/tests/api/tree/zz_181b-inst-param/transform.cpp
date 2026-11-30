// spec: §6.4 rule 3, §6.9
#include <slip/meta.h>
using namespace slip;
constexpr std::string dec(std::size_t n) {
  if (n == 0) return "0";
  std::string s;
  for (; n > 0; n /= 10) s.insert(s.begin(), static_cast<char>('0' + (n % 10)));
  return s;
}
consteval void transform() {
  info call = nodes_of(syntax::call)[0];
  info spec = callee_of(call);
  info cls = parent_of(spec);
  report(severity::note, "callee=" + display_string_of(spec) + " class=" + display_string_of(cls));
  std::vector<info> gs = lookup(cls, "g");
  gs.push_back(referent_of(callee_reference_of(call)));
  for (info g : gs) {
    for (info p : parameters_of(g)) {
      auto ds = declarations_of(p);
      report(severity::note, display_string_of(g) + " param " + display_string_of(p) + " declarations=" + dec(ds.size()));
      for (info d : ds) {
        range r = name_range_of(d);
        report(severity::note, std::string("  decl syntax_is_none=") + (syntax_of(d) == syntax::none ? "yes" : "no") +
                                   " parent=" + (parent_node_of(d) ? "yes" : "null") +
                                   " name_range=" + (r ? source_text_of(r) : std::string("<null>")));
      }
    }
  }
}
