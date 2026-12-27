#include "dep/dep.h"
namespace legacy {
struct H : OB { };
template <class T> struct O {
struct L : T, legacy::B {};
static int g() { L l; return l.AL::m(); }
};
}
int main() { return legacy::O<legacy::H>::g(); }
