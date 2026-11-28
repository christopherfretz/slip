// std: c++23
namespace std {
constexpr bool is_constant_evaluated() noexcept {
  return __builtin_is_constant_evaluated();
}
}

constexpr bool direct_ice() { return std::is_constant_evaluated(); }
constexpr bool leaf_ice() { return __builtin_is_constant_evaluated(); }
constexpr bool mid_ice() { return leaf_ice(); }
constexpr bool two_deep_ice() { return mid_ice(); }

constexpr int uses_if_consteval() {
  if consteval {
    return 1;
  } else {
    return 2;
  }
}

constexpr int two_deep_if_consteval() { return uses_if_consteval(); }

constexpr int extern_decl(int);

constexpr int safe_leaf(int x) { return x * 2; }
constexpr int safe_two_deep(int x) { return safe_leaf(x) + 1; }

void sink_b(bool);
void sink_i(int);

void f() {
  sink_b(std::is_constant_evaluated());
  sink_b(__builtin_is_constant_evaluated());
  sink_b(direct_ice());
  sink_b(two_deep_ice());

  sink_i(uses_if_consteval());
  sink_i(two_deep_if_consteval());
  sink_i(extern_decl(5));
  sink_i(safe_two_deep(10));
}
