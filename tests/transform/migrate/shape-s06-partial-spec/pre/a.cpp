#include "dep/dep.h"
namespace legacy {
template <class T>
struct Mine {
  static constexpr int k = 7;
};
template <class T>
struct DenseMapInfo<Mine<T> *> {
  static constexpr int v = Mine<T>::k;
};
class Fwd {
public:
  int x = 1;
};
constexpr int g() { return DenseMapInfo<Mine<int> *>::v; }
}
static_assert(legacy::g() == 7);
