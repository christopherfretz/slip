#define LIMIT 10
#define HOLDS(condition) (condition)
namespace lib {
inline bool less(int a, int b) { return a < b; }
inline bool greater(int a, int b) { return a > b; }
}  // namespace lib
bool same(bool b) { return b; }
int main() {
  return HOLDS(same(lib::less(2, 3))) && HOLDS(lib::less(9, LIMIT)) ? 0 : 1;
}
