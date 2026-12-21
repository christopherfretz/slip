#ifdef POST
extern "C" int fresh(int x) { return x; }
#else
extern "C" int old(int x) { return x; }
#endif
struct PM { operator int() const { return 0; } };
namespace M {
  char fresh(long) { return 0; }
  template<class T> struct id { using type = int; };
  template<class T> typename id<T>::type f(T, int x = sizeof(fresh(T{})))
      __attribute__((enable_if(x == 1, ""))) { return 1; }
  inline int f(...) { return 2; }
}
int use() { return M::f(PM{}); }
#include <cstdio>
int main() { std::printf("%d\n", use()); }
