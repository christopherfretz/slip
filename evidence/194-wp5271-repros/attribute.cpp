#define HAS_ATTR(x) __has_cpp_attribute(x)
#if HAS_ATTR(nodiscard) >= 201907L
#define ATTR [[nodiscard]]
#else
#define ATTR
#endif
ATTR int check();

namespace legacy {
int move();
int stay();
}
