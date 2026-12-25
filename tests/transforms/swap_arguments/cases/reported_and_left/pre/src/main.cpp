namespace lib {
constexpr int minus(int a, int b = 1) { return a - b; }
constexpr int from(int b, int a) { return a - b; }
}  // namespace lib
#define LESS_TWO(v) lib::minus(v, 2)
int main() {
  int (*p)(int, int) = lib::minus;
  return p(9, 1) + lib::minus(5) + LESS_TWO(5) + lib::minus(4, 3) == 16 ? 0 : 1;
}
