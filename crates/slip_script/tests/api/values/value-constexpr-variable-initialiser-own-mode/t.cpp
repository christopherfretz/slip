// std: c++23
namespace std {
constexpr bool is_constant_evaluated() noexcept {
  return __builtin_is_constant_evaluated();
}
}

constexpr bool kWasConst = std::is_constant_evaluated();

constexpr int pick() {
  if consteval {
    return 100;
  } else {
    return 200;
  }
}

constexpr int kPicked = pick();

void sink_b(bool);
void sink_i(int);

void f() {
  sink_b(kWasConst);
  sink_i(kPicked);
  sink_i(kPicked + 1);
}
