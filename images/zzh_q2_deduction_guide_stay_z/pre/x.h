int gint = 0;
namespace other { int oo = 1; }
namespace legacy {
struct Y { int v; };
template <class T> struct P { T v; };
template <class T> P(T) -> P<T>;
struct Z { int v; };
}
