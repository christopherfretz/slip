namespace acme {
#if V == 1
namespace v1 {
#elif V == 2
namespace v2 {
#endif
struct Y { int v; };
#if V == 1 || V == 2
}
#endif

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
