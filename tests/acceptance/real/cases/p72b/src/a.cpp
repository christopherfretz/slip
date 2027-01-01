// p72b: p72 with the step its item proposes (stay legacy::proj::t()). A test macro stringizes an exception type (as googletest's EXPECT_THROW does) and streams the literal
// through a function template, whose argument is the literal's type char[N]. The type is read-only and is
// respelled when the enclosing namespace moves, so N changes.
#include <vend.h>
#include <cstdio>
struct Message {
    template <class T> Message& operator<<(const T& v) { std::fputs(v, stderr); return *this; }
};
#define EXPECT_THROWS(stmt, type) \
    try { stmt; } catch (const type&) { } catch (...) { Message() << "throws a different type than " #type "."; }
namespace legacy::proj {
void f() { throw vend::Bad{}; }
int t() { EXPECT_THROWS(f(), vend::Bad); return 0; }
}  // namespace legacy::proj
int main() { return legacy::proj::t(); }
