// p72d: p72c with <memory> (the thread hooks of gthr-default.h): the stringized type goes to a plain function (no template argument made from the text).
#include <vend.h>
#include <cstdio>
#include <memory>
#define EXPECT_THROWS(stmt, type) \
    try { stmt; } catch (const type&) { } catch (...) { std::fputs("throws a different type than " #type ".", stderr); }
namespace legacy::proj {
void f() { throw vend::Bad{}; }
int t() { EXPECT_THROWS(f(), vend::Bad); return 0; }
}  // namespace legacy::proj
int main() { auto p = std::make_shared<int>(legacy::proj::t()); return *p; }
