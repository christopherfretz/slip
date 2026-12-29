#include "h1.h"
#include "h2.h"
namespace legacy::proj::sub {
using namespace imp;
int f() { R r{1}; A a{2}; B b{3}; return r.r + a.a + b.b; }
}
int main() { return legacy::proj::sub::f() - 6; }
