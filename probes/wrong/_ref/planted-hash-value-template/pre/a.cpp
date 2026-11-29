#include "dep/planted.h"
namespace legacy {
struct Key {
  int v;
};
constexpr int hash_value(const Key &k) { return k.v; }
}
constexpr int g() {
  legacy::Key k{1};
  return hash_value(k);
}
static_assert(g() == 1);
