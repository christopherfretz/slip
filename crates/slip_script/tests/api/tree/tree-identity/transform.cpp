// spec: §6.9 rule 3
// counters: api.tree_built

// Identity rule over every node of a unit of at least 2 000 nodes:
// `child_of(parent_node_of(n), part_of(n)) == n` (or membership in
// `children_of(parent_node_of(n), part_of(n))`), disjoint parts, no child
// under two parts, and `info::operator<=>` usable in sorted containers.
#include <slip/meta.h>

#include <algorithm>
#include <vector>

#ifndef __slip_lib_meta_tree
#error "__slip_lib_meta_tree must be defined"
#endif

using namespace slip;

constexpr bool is_list_part(part p) {
  unsigned u = static_cast<unsigned>(p);
  return u >= static_cast<unsigned>(part::arguments) &&
         u <= static_cast<unsigned>(part::attributes);
}

consteval void transform() {
  std::vector<info> all_nodes;
  for (unsigned s = 1; s <= static_cast<unsigned>(syntax::name_declarator); ++s) {
    for (info n : nodes_of(static_cast<syntax>(s))) all_nodes.push_back(n);
  }
  std::vector<info> stack;
  for (info n : all_nodes) {
    if (!parent_node_of(n)) stack.push_back(n);
  }

  std::vector<info> visited;
  unsigned identity_failures = 0;
  unsigned dup_part_failures = 0;

  while (!stack.empty()) {
    info n = stack.back();
    stack.pop_back();
    visited.push_back(n);

    info p = parent_node_of(n);
    part k = part_of(n);
    if (p) {
      if (k == part::none) {
        ++identity_failures;
      } else if (is_list_part(k)) {
        auto sibs = children_of(p, k);
        unsigned hits = 0;
        for (info c : sibs) {
          if (c == n) ++hits;
        }
        if (hits != 1) ++identity_failures;
      } else {
        if (child_of(p, k) != n) ++identity_failures;
      }

      auto all = children_of(p);
      unsigned all_hits = 0;
      for (info c : all) {
        if (c == n) ++all_hits;
      }
      if (all_hits != 1) ++identity_failures;
    } else {
      if (k != part::none) ++identity_failures;
    }

    auto kids = children_of(n);
    // Verify disjointness across every part that `n` actually has:
    // the union of all children returned by part queries equals `kids`.
    unsigned part_total = 0;
    for (unsigned u = 1; u <= static_cast<unsigned>(part::pattern); ++u) {
      part kp = static_cast<part>(u);
      if (is_list_part(kp)) {
        auto list = children_of(n, kp);
        part_total += static_cast<unsigned>(list.size());
        for (info c : list) {
          if (parent_node_of(c) != n || part_of(c) != kp) ++dup_part_failures;
        }
      } else {
        if (info c = child_of(n, kp)) {
          ++part_total;
          if (parent_node_of(c) != n || part_of(c) != kp) ++dup_part_failures;
        }
      }
    }
    if (part_total != kids.size()) ++dup_part_failures;

    for (info c : kids) stack.push_back(c);
  }

  // Use `operator<=>` on `info` to check every visited node is unique and
  // every node from `nodes_of` is reachable from the roots.
  std::sort(visited.begin(), visited.end());
  bool all_unique = std::adjacent_find(visited.begin(), visited.end()) == visited.end();
  bool all_reachable = true;
  for (info n : all_nodes) {
    if (!std::binary_search(visited.begin(), visited.end(), n)) all_reachable = false;
  }

  bool enough = visited.size() >= 2000;
  report(severity::note, enough ? "nodes>=2000: yes" : "nodes>=2000: no");
  report(severity::note, all_unique && all_reachable ? "unique: yes" : "unique: no");
  report(severity::note, identity_failures == 0 ? "identity: ok" : "identity: fail");
  report(severity::note, dup_part_failures == 0 ? "disjoint-parts: ok" : "disjoint-parts: fail");
}
