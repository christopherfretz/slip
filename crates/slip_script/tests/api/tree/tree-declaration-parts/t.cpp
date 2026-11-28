namespace outer {

int g = 10;

using Alias = int;
typedef double OldAlias;

enum Color { Red = 1, Green = 2 };

struct Widget {
  int x = 3;
  Widget(int a = 4) : x(a) {
    int local = x + 1;
    (void)local;
  }
};

template <class T>
T id(T v) {
  return v;
}

}  // namespace outer

namespace alias_ns = outer;
using outer::g;
using namespace outer;

static_assert(true, "ok");
