namespace acme {
#ifdef V2
namespace v2 {
#endif
struct Y { int v; };
#ifndef V2
#else
}
#endif

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
