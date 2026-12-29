#include "h1.h"
#include "h2.h"
namespace acme::proj {
namespace {
namespace blk = imp;
int f() { ::legacy::proj::imp::R r{1}; blk::A a{2}; blk::B b{3}; return r.r + a.a + b.b; }
}
int g() { return f(); }
}
int main() { return acme::proj::g() - 6; }
