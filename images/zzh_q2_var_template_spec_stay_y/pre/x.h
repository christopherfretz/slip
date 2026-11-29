int gint = 0;
namespace other { int oo = 1; }
namespace legacy {
struct Y { int v; };
template <class T> constexpr int vt = 1;
template <> constexpr int vt<int> = 2;
struct Z { int v; };
}
