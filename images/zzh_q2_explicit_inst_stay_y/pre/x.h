int gint = 0;
namespace other { int oo = 1; }
namespace legacy {
struct Y { int v; };
template <class T> struct P { T v; void f() {} };
template struct P<int>;
struct Z { int v; };
}
