#ifdef ASAN_BUILD
#ifdef __cplusplus
extern "C" {
#endif
void f();
#ifdef __cplusplus
}
#endif
#endif

namespace legacy {
int move();
int stay();
}
