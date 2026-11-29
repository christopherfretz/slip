#include "dep/dep.h"
#define BEGIN_NS namespace acme {
#define END_NS }
BEGIN_NS
struct Mine {};
} namespace legacy {
template <>
struct Info<acme::Mine> {
  static constexpr int v = 1;
};
} namespace acme {
constexpr int g() { return legacy::Info<Mine>::v; }
END_NS
static_assert(acme::g() == 1);
