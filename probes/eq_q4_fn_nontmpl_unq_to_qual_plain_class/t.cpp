// std: c++20
#include "side.h"
namespace N {
int g(int);
struct S {
#ifdef B
  friend int N::g(int);
#else
  friend int g(int);
#endif
};
}
