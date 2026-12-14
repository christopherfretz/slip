#include <limits.h>
#if !defined(PATH_MAX)
#if defined(__GNU__)
#define PATH_MAX 4096
#elif defined(__MVS__)
#define PATH_MAX _XOPEN_PATH_MAX
#endif
#endif
char bytes[PATH_MAX];

namespace legacy {
int move();
int stay();
}
