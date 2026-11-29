namespace other { struct O { int v; }; }
namespace acme {
struct Y { int v; };

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
namespace std2 { inline int s() { return 0; } }
namespace { inline int anon() { return 0; } }
