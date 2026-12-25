struct [[nodiscard]] A { [[maybe_unused]] int f; void m [[deprecated]] (int p [[maybe_unused]]) const; };
[[noreturn]] void nr(); void at(__attribute__((unused)) int x); struct B : [[unknown::a]] A { };
int * [[unknown::b]] pp; [[]] int em; [[using gnu: const, pure]] int us(); int trail() __attribute__((const)); alignas(int) alignas(4 * 2) char buf[2];
enum En { a1 [[deprecated]], a2 }; namespace [[deprecated]] ns { }
void f(int i) { [[unlikely]] i++; [[unknown::q]]; for ([[maybe_unused]] int j = 0;;) {} [[assume(i > 0)]];  auto l = [] () __attribute__((always_inline)) {}; }
template<class T> void tp(); extern "C++" [[noreturn]] void ex();
