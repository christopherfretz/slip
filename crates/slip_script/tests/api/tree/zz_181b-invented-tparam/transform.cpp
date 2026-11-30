// spec: §6.9
#include <slip/meta.h>
using namespace slip;
constexpr std::string dec(std::size_t n) {
  if (n == 0) return "0";
  std::string s;
  for (; n > 0; n /= 10) s.insert(s.begin(), static_cast<char>('0' + (n % 10)));
  return s;
}
consteval void transform() {
  for (info t : nodes_of(syntax::template_declaration)) {
    report(severity::note, "template " + identifier_of(t) + " tparams=" + dec(children_of(t, part::template_parameters).size()));
    if (info p = child_of(t, part::pattern))
      report(severity::note, "  pattern tparams=" + dec(children_of(p, part::template_parameters).size()));
  }
  for (info p : nodes_of(syntax::parameter_declaration)) {
    range r = name_range_of(p);
    report(severity::note, "param name=`" + identifier_of(p) + "` named=" + (r ? source_text_of(r) : std::string("<null>")));
  }
}
