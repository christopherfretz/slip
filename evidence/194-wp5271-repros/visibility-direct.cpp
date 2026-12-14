#define HAS_ATTR(x) __has_cpp_attribute(x)
#if __has_cpp_attribute(gnu::visibility)
#endif
#if !(defined(_AIX) && defined(__GNUC__) && !defined(__clang__))
#define VIS __attribute__((visibility("hidden")))
#else
#define VIS
#endif
VIS int checked;

namespace legacy {
int move();
int stay();
}
