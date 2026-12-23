using info = decltype(^^int);
int f();
namespace q { int f(); constexpr info r = ^^old; inline int c() { return f(); } }
