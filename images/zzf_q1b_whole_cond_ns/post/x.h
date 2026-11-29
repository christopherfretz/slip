namespace acme {

} namespace legacy { 
struct S { int v; };
} namespace acme { 

#ifdef V2
namespace v2 { struct Y { int v; }; }
#endif

} namespace legacy { 
struct T { int v; };
} namespace acme { 

}
