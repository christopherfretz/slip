int gint = 0;
namespace other { int oo = 1; }
namespace acme {

} namespace legacy { 
struct Y { int v; };
} namespace acme { 

template <class T> struct P { T v; void f(); };
template <> void P<int>::f() {}
struct Z { int v; };
}
