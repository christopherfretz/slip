namespace lib {
constexpr int minus(int a, int b) { return a - b; }
constexpr int from(int b, int a) { return a - b; }
}  // namespace lib
int main() {
  int left = 7;
  bool nested = lib::from(lib::from(3, 4), lib::from(2, 9)) == 6;
  bool spread = lib::from((2 +
                            1),  // first
                           left /* the larger */ + 1) == 5;
  return nested && spread ? 0 : 1;
}
