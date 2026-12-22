// spec: §6.9 rule 5
// steps: 100000000
// Over every value of `syntax`, `nodes_of` returns each node of the unit
// exactly once; parents, parts and children agree; and `nodes_of(s, n)` is
// what a walk of `children_of` from `n` meets.
#include <slip/meta.h>

using namespace slip;

consteval void check(bool ok, std::string_view what) {
  report(severity::note, std::string(what) + (ok ? ": yes" : ": NO"));
}


consteval bool contains(const std::vector<info>& v, info n) {
  for (info x : v) if (x == n) return true;
  return false;
}

consteval void transform() {
  std::vector<info> all;
  bool once = true, back = true, once_as_part = true, ordered = true;
  for (unsigned s = 0; s != 200; ++s)
    for (info n : nodes_of(static_cast<syntax>(s))) {
      once = once && !contains(all, n) && syntax_of(n) == static_cast<syntax>(s) && s != 0;
      all.push_back(n);
    }
  for (info n : all) {
    if (parent_node_of(n))
      back = back && contains(children_of(parent_node_of(n), part_of(n)), n);
    else
      back = back && part_of(n) == part::none;
    std::vector<info> children = children_of(n), by_part;
    for (unsigned p = 0; p != 200; ++p) {
      std::vector<info> some = children_of(n, static_cast<part>(p));
      info one = child_of(n, static_cast<part>(p));
      bool list = p >= static_cast<unsigned>(part::arguments);
      once_as_part = once_as_part && (list || some.size() <= 1) &&
                     one == (list || some.empty() ? info() : some[0]) &&
                     (!one || parent_node_of(one) == n);
      for (info c : some) by_part.push_back(c);
    }
    once_as_part = once_as_part && by_part.size() == children.size();
    // The subtree: the node itself and its children's, in that order.
    for (unsigned s = 1; s != 200; ++s) {
      std::vector<info> within = nodes_of(static_cast<syntax>(s), n), again;
      if (syntax_of(n) == static_cast<syntax>(s)) again.push_back(n);
      for (info c : children)
        for (info d : nodes_of(static_cast<syntax>(s), c)) again.push_back(d);
      ordered = ordered && within == again;
    }
  }
  check(all.size() > 40, "there are nodes");
  check(once, "each node has one syntax");
  check(back, "a node is a child of its parent, by its part");
  check(once_as_part, "the parts of a node are its children");
  check(ordered, "nodes_of(s, n) is the subtree of n");
}
