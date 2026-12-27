#include "dep/dep.h"
namespace legacy {
int f0() { return K(); }
int f1() { return C0(); }
int f2() { return C1(); }
int f3() { return C2(); }
int f4() { return C3(); }
int f5() { return C4(); }
int f6() { return C5(); }
int f7() { return C6(); }
int f8() { return C7(); }
int f9() { return C8(); }
}
int n();
int main() { return legacy::f9() + n(); }
