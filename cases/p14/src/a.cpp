#include "h1.h"
#include "h2.h"
namespace legacy::proj {
namespace {
namespace blk = imp;
int f() { blk::R r{1}; blk::A a{2}; return r.r + a.a; }
}
int g() { return f(); }
}
int main() { return legacy::proj::g() - 3; }
