#ifdef O
namespace other {
#endif
namespace acme {
struct Y { int v; };

} namespace legacy { 
int w();
} namespace acme { 

struct Z { int v; };
}
#ifdef O
}
#endif
