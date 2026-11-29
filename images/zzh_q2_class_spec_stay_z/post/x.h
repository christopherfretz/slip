int gint = 0;
namespace other { int oo = 1; }
namespace acme {
struct Y { int v; };
template <class T> struct P { T v; };
template <> struct P<int> { int v; };

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
