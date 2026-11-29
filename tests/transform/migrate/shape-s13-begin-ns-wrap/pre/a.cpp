#include "dep/dep.h"
#define BEGIN_NS namespace legacy {
#define END_NS }
BEGIN_NS
struct Mine {};
template <>
struct Info<Mine> {
  static constexpr int v = 1;
};
constexpr int g() { return Info<Mine>::v; }
END_NS
static_assert(legacy::g() == 1);
