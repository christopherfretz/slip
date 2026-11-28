namespace std {
constexpr bool is_constant_evaluated() noexcept {
  return __builtin_is_constant_evaluated();
}
}

void sink(bool);

constexpr bool check() { return std::is_constant_evaluated(); }

void f() {
  sink(std::is_constant_evaluated());
  sink(__builtin_is_constant_evaluated());
  sink(check());
}
