#define REQUIRE(condition) \
  if (!(condition)) return 1
#define CHECK(condition) check(condition)
namespace lib {
inline bool less(int a, int b) { return a < b; }
inline bool greater(int a, int b) { return a > b; }
}  // namespace lib
bool same(bool b) { return b; }
int check(bool b) { return b ? 0 : 1; }
int whole() {
  REQUIRE(lib::less(2, 3));
  return 0;
}
int inner() { return CHECK(same(lib::less(3, 4))); }
int main() { return whole() + inner(); }
