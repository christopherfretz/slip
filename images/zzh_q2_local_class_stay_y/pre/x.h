int gint = 0;
namespace other { int oo = 1; }
namespace legacy {
struct Y { int v; };
inline int g3() { struct L { int v; }; return L{}.v; }
struct Z { int v; };
}
