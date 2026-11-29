#ifdef O
#define OTHER_BEGIN namespace other {
#define OTHER_END }
#else
#define OTHER_BEGIN
#define OTHER_END
#endif
OTHER_BEGIN
namespace legacy {
struct Y { int v; };
}
OTHER_END
