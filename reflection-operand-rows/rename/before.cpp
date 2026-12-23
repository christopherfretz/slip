using info = decltype(^^int);
int f();
namespace q { int old(); constexpr info r = ^^old; inline int c() { return old(); } }
static_assert(q::r != ^^::f);
