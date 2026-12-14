#ifdef __cplusplus
#define C_BEGIN extern "C" {
#define C_END }
#else
#define C_BEGIN
#define C_END
#endif
C_BEGIN
void f();
C_END
C_BEGIN
void g();
C_END

namespace legacy {
int move();
int stay();
}
