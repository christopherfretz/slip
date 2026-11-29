#include "dep/dep.h"
namespace acme {
template <class T>
struct Mine {
  static constexpr int k = 7;
};
} namespace legacy {
template <class T>
struct DenseMapInfo<acme::Mine<T> *> {
  static constexpr int v = acme::Mine<T>::k;
};
class Fwd {
public:
  int x = 1;
};
} namespace acme {
constexpr int g() { return legacy::DenseMapInfo<Mine<int> *>::v; }
}
static_assert(acme::g() == 7);
