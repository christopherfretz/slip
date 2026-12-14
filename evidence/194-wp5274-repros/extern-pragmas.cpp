#ifdef __clang__
#define STRICT_BEGIN _Pragma("clang diagnostic push")
#define STRICT_END _Pragma("clang diagnostic pop")
#else
#define STRICT_BEGIN
#define STRICT_END
#endif
#ifdef __cplusplus
#define C_BEGIN extern "C" { STRICT_BEGIN
#define C_END STRICT_END }
#else
#define C_BEGIN STRICT_BEGIN
#define C_END STRICT_END
#endif
C_BEGIN
void f();
C_END

namespace legacy {
int move();
int stay();
}
