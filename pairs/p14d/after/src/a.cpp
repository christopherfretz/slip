#include "h1.h"
#include "h2.h"
namespace acme::proj::sub {
using namespace ::legacy::proj::sub::imp; using namespace ::acme::proj::sub::imp;
int f() { ::legacy::proj::sub::imp::R r{1}; A a{2}; B b{3}; return r.r + a.a + b.b; }
}
int main() { return acme::proj::sub::f() - 6; }
