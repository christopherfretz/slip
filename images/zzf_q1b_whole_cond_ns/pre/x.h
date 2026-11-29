namespace legacy {
struct S { int v; };
#ifdef V2
namespace v2 { struct Y { int v; }; }
#endif
struct T { int v; };
}
