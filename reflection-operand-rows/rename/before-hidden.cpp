using info = decltype(^^int);
int f();
namespace q { int f(); constexpr info r = ^^f; inline int c() { return f(); } }
static_assert(q::r != ^^::f);
