namespace lib {
constexpr int minus(int a, int b) { return a - b; }
constexpr int from(int b, int a) { return a - b; }
}  // namespace lib
int main() {
  int left = 7;
  bool nested = lib::minus(lib::minus(9, 2), lib::minus(4, 3)) == 6;
  bool spread = lib::minus(left /* the larger */ + 1,  // first
                           (2 +
                            1)) == 5;
  return nested && spread ? 0 : 1;
}
