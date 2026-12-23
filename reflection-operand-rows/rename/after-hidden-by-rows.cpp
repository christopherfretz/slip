using info = decltype(^^int);
int f();
namespace q { int fresh(); constexpr info r = ^^f; inline int c() { return fresh(); } }
static_assert(q::r == ^^::f);
