#include "lib.h"
#include "h1.h"
#include "h2.h"
namespace legacy::proj {
namespace {
namespace blk = sub::imp;
int f() { blk::R r{1}; blk::A a{2}; blk::B b{3}; return r.r + a.a + b.b; }
}
int g() { return f(); }
}
int main() { return legacy::proj::g() - 6; }
