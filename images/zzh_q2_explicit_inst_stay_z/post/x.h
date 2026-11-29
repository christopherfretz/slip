int gint = 0;
namespace other { int oo = 1; }
namespace acme {
struct Y { int v; };
template <class T> struct P { T v; void f() {} };
template struct P<int>;

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
