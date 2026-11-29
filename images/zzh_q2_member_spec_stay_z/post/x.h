int gint = 0;
namespace other { int oo = 1; }
namespace acme {
struct Y { int v; };
template <class T> struct P { T v; void f(); };
template <> void P<int>::f() {}

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
