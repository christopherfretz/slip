#pragma once
int check(const char *text, int value);
#ifdef TEXT
#define EXPECT(V) check("x", 3)
#else
#define EXPECT(V) check("x", V)
#endif
namespace legacy {
template <class T> struct Box { T v; };
namespace detail {
inline int Take(int) { return 3; }
inline int Take(long) { return 4; }
}
}
#define EXPECT_TAKE(E) EXPECT(legacy::detail::Take(E))
