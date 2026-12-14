#define HAS_ATTR(x) __has_cpp_attribute(x)
#if __has_cpp_attribute(nodiscard) >= 201907L
#define ATTR [[nodiscard]]
#else
#define ATTR
#endif
ATTR int check();

namespace legacy {
int move();
int stay();
}
