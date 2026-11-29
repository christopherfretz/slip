int gint = 0;
namespace other { int oo = 1; }
namespace acme {
struct Y { int v; };
inline auto lam = [](int i) { return i; };

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
