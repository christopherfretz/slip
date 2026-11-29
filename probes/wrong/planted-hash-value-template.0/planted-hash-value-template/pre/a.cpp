#include "dep/planted.h"
namespace acme {
struct Key {
  int v;
};
constexpr int hash_value(const Key &k) { return k.v; }
}
constexpr int g() {
  acme::Key k{1};
  return hash_value(k);
}
static_assert(g() == 1);
