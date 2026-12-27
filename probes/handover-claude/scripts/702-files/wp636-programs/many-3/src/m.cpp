#include "dep/dep.h"
namespace legacy {
int f0() { return K(); }
int f1() { return K(); }
int f2() { return K(); }
int unrelated() { return 2; }
}
int main() { return legacy::f0() + legacy::f1() + legacy::f2() + legacy::unrelated(); }
