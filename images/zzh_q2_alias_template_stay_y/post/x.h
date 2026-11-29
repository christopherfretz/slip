int gint = 0;
namespace other { int oo = 1; }
namespace acme {

} namespace legacy { 
struct Y { int v; };
} namespace acme { 

template <class T> struct P { T v; };
template <class T> using A = P<T>;
struct Z { int v; };
}
