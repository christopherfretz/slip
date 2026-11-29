namespace acme {
#ifdef A
namespace a {
#endif
#ifdef B
namespace b {
#endif
struct Y { int v; };
#ifdef A
}
#endif
struct T { int v; };
#ifdef B
}
#endif

} namespace legacy { 
struct U { int v; };
} namespace acme { 

}
