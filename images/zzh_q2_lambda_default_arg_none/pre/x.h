int gint = 0;
namespace other { int oo = 1; }
namespace legacy {
struct Y { int v; };
inline int dl(int (*p)(int) = [](int i) { return i; }) { return p(1); }
struct Z { int v; };
}
