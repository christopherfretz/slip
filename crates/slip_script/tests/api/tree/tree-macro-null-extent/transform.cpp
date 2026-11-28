// spec: §6.9 rule 8

// A node whose tokens come from a macro expansion is a node; its
// extent is null when Kiln gives none, and nothing here refuses.
#include <slip/meta.h>

using namespace slip;

constexpr std::string dec(std::size_t n) {
  if (n == 0) return "0";
  std::string s;
  for (; n > 0; n /= 10) s.insert(s.begin(), static_cast<char>('0' + (n % 10)));
  return s;
}

consteval void transform() {
  info fn = declarations_of(lookup("macro_user")[0])[0];
  auto bins = nodes_of(syntax::binary, fn);
  unsigned null_extents = 0;
  unsigned non_null_extents = 0;
  for (info b : bins) {
    info l = child_of(b, part::left);
    info r = child_of(b, part::right);
    bool walked = l && r && parent_node_of(l) == b && parent_node_of(r) == b;
    range ext = extent_of(b);
    if (ext) {
      ++non_null_extents;
    } else {
      ++null_extents;
    }
    report(severity::note,
           std::string("binary walked=") + (walked ? "yes" : "no") +
               " extent=" + (ext ? source_text_of(ext) : "<null>"));
  }
  report(severity::note,
         "summary: total=" + dec(bins.size()) +
             " null=" + dec(null_extents) +
             " non_null=" + dec(non_null_extents));
}
