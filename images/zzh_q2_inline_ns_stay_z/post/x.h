int gint = 0;
namespace other { int oo = 1; }
namespace acme {
struct Y { int v; };
inline namespace v1 { struct I { int v; }; }

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
