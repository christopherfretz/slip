int gint = 0;
namespace other { int oo = 1; }
namespace acme {
struct Y { int v; };
template <class T> constexpr int vt = 1;
template <> constexpr int vt<int> = 2;

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
