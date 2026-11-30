// spec: §6.9
// Reviewer probe: every version 0 query on every node of the tree.
#include <slip/meta.h>

#include <string>
#include <utility>
#include <vector>

using namespace slip;

constexpr std::string dec(std::size_t n) {
  if (n == 0) return "0";
  std::string s;
  for (; n > 0; n /= 10) s.insert(s.begin(), static_cast<char>('0' + (n % 10)));
  return s;
}

consteval const char* code_name(errc c) {
  switch (c) {
    case errc::invalid_handle: return "invalid_handle";
    case errc::wrong_kind: return "wrong_kind";
    case errc::invalid_argument: return "invalid_argument";
    case errc::unsupported: return "unsupported";
    default: return "other";
  }
}

struct tally {
  std::vector<std::pair<std::string, unsigned>> rows;
  constexpr void add(const std::string& k) {
    for (auto& r : rows) {
      if (r.first == k) {
        ++r.second;
        return;
      }
    }
    rows.push_back({k, 1});
  }
};

consteval const char* sort_of(info n) {
  if (is_declaration(n)) return "D";
  if (is_reference(n)) return "R";
  if (is_expression(n)) return "X";
  if (is_entity(n)) return "E";
  return "?";
}

#define Q(name, expr)                                                   \
  do {                                                                  \
    try {                                                               \
      (void)(expr);                                                     \
      t.add(std::string(name) + " " + sort_of(n) + ": ok");             \
    } catch (const error& e) {                                          \
      t.add(std::string(name) + " " + sort_of(n) + ": " + code_name(e.code())); \
    }                                                                   \
  } while (false)

consteval void transform() {
  std::vector<info> all;
  for (unsigned s = 1; s <= 65; ++s) {
    for (info n : nodes_of(static_cast<syntax>(s))) all.push_back(n);
  }
  std::vector<info> refs;
  for (info n : all) {
    for (info c : children_of(n)) {
      if (is_reference(c)) refs.push_back(c);
    }
  }
  all.insert(all.end(), refs.begin(), refs.end());
  tally t;
  unsigned decl_not_in_declarations_of = 0;
  unsigned null_entity = 0;
  for (info n : all) {
    Q("identifier_of", identifier_of(n));
    Q("display_string_of", display_string_of(n));
    Q("entity_of", entity_of(n));
    Q("name_range_of", name_range_of(n));
    Q("extent_of", extent_of(n));
    Q("source_text_of", source_text_of(extent_of(n)));
    Q("is_definition", is_definition(n));
    Q("is_call", is_call(n));
    Q("callee_of", callee_of(n));
    Q("callee_reference_of", callee_reference_of(n));
    Q("arguments_as_written", arguments_as_written(n));
    Q("referent_of", referent_of(n));
    Q("copy", copy(n));
    Q("enclosing_declaration_of", enclosing_declaration_of(n));
    Q("operator_of", operator_of(n));
    if (is_expression(n) && is_call(n)) {
      std::vector<info> targs;
      try { targs = children_of(n, part::arguments); } catch (const error&) {}
      for (info a : arguments_as_written(n)) {
        bool in_tree = false;
        for (info c : targs) in_tree = in_tree || c == a;
        if (!in_tree)
          t.add(std::string("v0 arg not a tree argument: ") + source_text_of(extent_of(a)) +
                " parent=" + (parent_node_of(a) ? "yes" : "null") + " syntax=" +
                dec(static_cast<unsigned>(syntax_of(a))));
      }
      try {
        info cr = callee_reference_of(n);
        if (cr && !parent_node_of(cr))
          t.add(std::string("callee reference without parent: ") + source_text_of(extent_of(cr)));
      } catch (const error&) {}
    }
    if (is_declaration(n)) {
      info en = entity_of(n);
      if (en) {
        for (info r : references_to(en)) {
          if (!parent_node_of(r))
            t.add(std::string("reference without parent: ") + identifier_of(en));
        }
        try {
          if (is_function(en) || is_template(en)) {
            for (info c : calls_to(en)) {
              if (!parent_node_of(c))
                t.add(std::string("v0 call without parent: ") + source_text_of(extent_of(c)));
            }
          }
        } catch (const error&) {}
      }
    }
    if (is_declaration(n)) {
      info e = entity_of(n);
      if (!e) {
        ++null_entity;
        t.add(std::string("null entity_of: syntax ") + dec(static_cast<unsigned>(syntax_of(n))));
        continue;
      }
      try {
        bool found = false;
        for (info d : declarations_of(e)) found = found || d == n;
        if (!found) {
          ++decl_not_in_declarations_of;
          t.add(std::string("decl not in declarations_of(entity_of): syntax ") +
                dec(static_cast<unsigned>(syntax_of(n))));
        }
      } catch (const error& x) {
        t.add(std::string("declarations_of(entity_of(d)) threw ") + code_name(x.code()) +
              ": syntax " + dec(static_cast<unsigned>(syntax_of(n))));
      }
    }
  }
  for (auto& r : t.rows) report(severity::note, r.first + " x" + dec(r.second));
  report(severity::note, "nodes=" + dec(all.size()));
}
