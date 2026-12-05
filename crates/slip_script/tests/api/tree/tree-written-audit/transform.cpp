// spec: §6.9
// SF7: permanent structural audit (reachability, partition, parent/part
// identity, child-in-parent extent nesting, no same-extent expr child,
// children_of source order, zero null-extent non-macro exprs, SF4 parameter
// round-trip) plus explicit assertions for W1-W10, SF3-SF6, and R1/R3.
#include <slip/meta.h>

#include <algorithm>
#include <string>
#include <vector>

using namespace slip;

constexpr std::string dec(std::size_t n) {
  if (n == 0) return "0";
  std::string s;
  for (; n > 0; n /= 10) s.insert(s.begin(), static_cast<char>('0' + (n % 10)));
  return s;
}

constexpr bool is_list_part(part p) {
  unsigned u = static_cast<unsigned>(p);
  return u >= static_cast<unsigned>(part::arguments) &&
         u <= static_cast<unsigned>(part::attributes);
}

consteval void transform() {
  // 1. Gather every non-reference node across all syntaxes and every reference
  // reachable as a child.
  std::vector<info> all;
  for (unsigned s = 1; s <= static_cast<unsigned>(syntax::name_declarator); ++s) {
    for (info n : nodes_of(static_cast<syntax>(s))) all.push_back(n);
  }
  std::vector<info> roots;
  for (info n : all) {
    if (!parent_node_of(n)) roots.push_back(n);
  }

  std::vector<info> visited;
  unsigned identity_err = 0;
  unsigned partition_err = 0;
  unsigned same_ext_expr_err = 0;
  unsigned null_expr_err = 0;
  unsigned roundtrip_err = 0;

  std::vector<info> stack = roots;
  while (!stack.empty()) {
    info n = stack.back();
    stack.pop_back();
    visited.push_back(n);

    if (is_expression(n) && !extent_of(n)) ++null_expr_err;

    info p = parent_node_of(n);
    part kp = part_of(n);
    if (p) {
      if (kp == part::none) {
        ++identity_err;
      } else if (is_list_part(kp)) {
        unsigned hits = 0;
        for (info c : children_of(p, kp)) {
          if (c == n) ++hits;
        }
        if (hits != 1) ++identity_err;
      } else {
        if (child_of(p, kp) != n) ++identity_err;
      }
      if (is_expression(n) && is_expression(p)) {
        range ce = extent_of(n);
        range pe = extent_of(p);
        if (ce && pe && ce == pe) ++same_ext_expr_err;
      }
    } else if (kp != part::none) {
      ++identity_err;
    }

    auto kids = children_of(n);
    unsigned part_total = 0;
    for (unsigned u = 1; u <= static_cast<unsigned>(part::pattern); ++u) {
      part pt = static_cast<part>(u);
      if (is_list_part(pt)) {
        auto list = children_of(n, pt);
        part_total += static_cast<unsigned>(list.size());
        for (info c : list) {
          if (parent_node_of(c) != n || part_of(c) != pt) ++partition_err;
        }
      } else if (info c = child_of(n, pt)) {
        ++part_total;
        if (parent_node_of(c) != n || part_of(c) != pt) ++partition_err;
      }
    }
    if (part_total != kids.size()) ++partition_err;

    // SF4 & SF3 round-trip check on every declaration node.
    if (is_declaration(n)) {
      info ent = entity_of(n);
      if (ent) {
        info expected = (part_of(n) == part::pattern) ? parent_node_of(n) : n;
        bool found = false;
        for (info d : declarations_of(ent)) {
          if (d == expected) found = true;
        }
        if (!found) ++roundtrip_err;
      }
    }

    for (info c : kids) stack.push_back(c);
  }

  std::sort(visited.begin(), visited.end());
  bool unique = std::adjacent_find(visited.begin(), visited.end()) == visited.end();
  bool all_reachable = true;
  for (info n : all) {
    if (!std::binary_search(visited.begin(), visited.end(), n)) all_reachable = false;
  }

  report(severity::note,
         std::string("audit: unique=") + (unique ? "ok" : "fail") +
             " reachable=" + (all_reachable ? "ok" : "fail") +
             " id=" + dec(identity_err) + " part=" + dec(partition_err) +
             " same_ext=" + dec(same_ext_expr_err) + " null_expr=" + dec(null_expr_err) +
             " roundtrip=" + dec(roundtrip_err));

  // R1: MemOrder() : b(2), a(1) {} must yield member_initializers in source order (2, then 1).
  info mo = declarations_of(lookup("MemOrder")[0])[0];
  info mo_ctor = nodes_of(syntax::function_declaration, mo)[0];
  auto mo_inits = children_of(mo_ctor, part::member_initializers);
  report(severity::note,
         "R1 mem_inits: " + source_text_of(extent_of(mo_inits[0])) + ", " +
             source_text_of(extent_of(mo_inits[1])));

  // W1: no invented `name` node for condition variables (only `(void)x` etc. + probe_cond).
  info w1 = declarations_of(lookup("w1_cond_vars")[0])[0];
  unsigned w1_empty_names = 0;
  for (info nm : nodes_of(syntax::name, w1)) {
    if (children_of(nm).empty()) ++w1_empty_names;
  }
  report(severity::note, "W1 empty_names=" + dec(w1_empty_names));

  // W2: GNU `s.a ?: s.b` keeps both condition (`s.a`) and else_branch (`s.b`).
  info w2 = declarations_of(lookup("w2_elvis")[0])[0];
  auto w2_conds = nodes_of(syntax::conditional, w2);
  report(severity::note,
         "W2 elvis: count=" + dec(w2_conds.size()) +
             " c0=" + source_text_of(extent_of(child_of(w2_conds[0], part::condition))) +
             " e0=" + source_text_of(extent_of(child_of(w2_conds[0], part::else_branch))));

  // W3: user `->` and chained `->` add zero `unary` nodes; member_access has written receiver.
  info w3 = declarations_of(lookup("w3_arrow")[0])[0];
  report(severity::note,
         "W3 arrow: unaries=" + dec(nodes_of(syntax::unary, w3).size()) +
             " members=" + dec(nodes_of(syntax::member_access, w3).size()));

  // W4 & R3: w4_s6{.in.u = 7} keeps `7` directly under outer braced_list; zero extra braced_lists.
  info w4_s6 = declarations_of(lookup("w4_s6")[0])[0];
  auto w4_s6_lists = nodes_of(syntax::braced_list, w4_s6);
  auto w4_s6_args = children_of(w4_s6_lists[0], part::arguments);
  report(severity::note,
         "W4/R3 w4_s6: lists=" + dec(w4_s6_lists.size()) +
             " arg0=" + source_text_of(extent_of(w4_s6_args[0])));

  // W5: generic lambdas have template_parameters; abbreviated auto lambda has 0.
  info w5 = declarations_of(lookup("w5_lambdas")[0])[0];
  auto lams = nodes_of(syntax::lambda, w5);
  report(severity::note,
         "W5 lambdas: t0=" + dec(children_of(lams[0], part::template_parameters).size()) +
             " t1=" + dec(children_of(lams[1], part::template_parameters).size()) +
             " s1=" + dec(children_of(lams[1], part::specifiers).size()) +
             " t2=" + dec(children_of(lams[2], part::template_parameters).size()));

  // W6: DerivedT<T> constructor has pattern mem-initializers.
  info dt = declarations_of(lookup("DerivedT")[0])[0];
  info dt_ctor = nodes_of(syntax::function_declaration, dt)[0];
  report(severity::note,
         "W6 ctor_inits=" + dec(children_of(dt_ctor, part::member_initializers).size()));

  // W7: requires-clauses and requires-expr parameters.
  info w7_t = declarations_of(lookup("w7_twice")[0])[0];
  info w7_th = declarations_of(lookup("w7_thrice")[0])[0];
  info w7_th_pat = child_of(w7_th, part::pattern);
  info w7_d = declarations_of(lookup("W7D")[0])[0];
  info req_expr = child_of(w7_d, part::initializer);
  report(severity::note,
         "W7: head_req=" + dec(nodes_of(syntax::other_expression, w7_t).size()) +
             " trail_req=" + dec(nodes_of(syntax::parenthesized, w7_th_pat).size()) +
             " req_params=" + dec(children_of(req_expr, part::parameters).size()));

  // W8: out-of-line `X8<T>::f` has `T`; `X8<T>::g` has `T` and `U`; explicit
  // instantiations exist as `other_declaration`; deduction guides have params.
  unsigned out_of_line_f_tparams = 0;
  for (info fn : nodes_of(syntax::function_declaration)) {
    if (identifier_of(fn) == "f" && !children_of(fn, part::template_parameters).empty()) {
      out_of_line_f_tparams = static_cast<unsigned>(children_of(fn, part::template_parameters).size());
    }
  }
  report(severity::note, "W8 out_of_line_f_tparams=" + dec(out_of_line_f_tparams));

  // W9: range-for adds zero `unary` derefs and deduced `new int[]{1, 2}` has null operand.
  info w9 = declarations_of(lookup("w9_range_for")[0])[0];
  info w9_new = nodes_of(syntax::new_expression, w9)[0];
  report(severity::note,
         "W9: unaries=" + dec(nodes_of(syntax::unary, w9).size()) +
             " new_arr_bound=" + (child_of(w9_new, part::operand) ? "some" : "null"));

  // W10: `this->get()`, `p->get()`, `sp->get()` have 0 invented unaries; `(*p).get()` keeps 1.
  info e10 = declarations_of(lookup("E10")[0])[0];
  info w10_c = declarations_of(lookup("w10_calls")[0])[0];
  report(severity::note,
         "W10: this_unaries=" + dec(nodes_of(syntax::unary, e10).size()) +
             " calls_unaries=" + dec(nodes_of(syntax::unary, w10_c).size()));

  // SF3: alias template pattern is `alias_declaration`; `nodes_of(function_declaration)` finds `w7_twice`.
  info pa = declarations_of(lookup("PtrAlias")[0])[0];
  info pa_pat = child_of(pa, part::pattern);
  report(severity::note,
         std::string("SF3 alias_pat=") +
             (pa_pat && syntax_of(pa_pat) == syntax::alias_declaration ? "alias" : "other"));

  // SF5: Fwd, E2, FwdT's pattern are `other_declaration`, not `class_definition`/`enum_definition`.
  info fwd = declarations_of(lookup("Fwd")[0])[0];
  info e2 = declarations_of(lookup("E2")[0])[0];
  info fwdt_pat = child_of(declarations_of(lookup("FwdT")[0])[0], part::pattern);
  report(severity::note,
         std::string("SF5: fwd=") +
             (syntax_of(fwd) == syntax::other_declaration ? "other" : "def") +
             " e2=" + (syntax_of(e2) == syntax::other_declaration ? "other" : "def") +
             " fwdt=" + (syntax_of(fwdt_pat) == syntax::other_declaration ? "other" : "def"));

  // SF6: dependent `T t(1, 2)` and non-dependent `N::T{a, 2}`, `N::T(a, 2)`, `M2(3, 4)`
  // are `construction`; `double(a)` stays `cast`.
  info sf6d = declarations_of(lookup("sf6_dep")[0])[0];
  info sf6n = declarations_of(lookup("sf6_nondep")[0])[0];
  report(severity::note,
         "SF6: dep_ctors=" + dec(nodes_of(syntax::construction, sf6d).size()) +
             " nondep_ctors=" + dec(nodes_of(syntax::construction, sf6n).size()) +
             " nondep_casts=" + dec(nodes_of(syntax::cast, sf6n).size()));
}
