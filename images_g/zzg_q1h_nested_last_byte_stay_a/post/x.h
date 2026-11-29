namespace acme {

} namespace legacy { 
struct A { int v; };
} namespace acme { 

namespace v2 {
struct Y { int v; };

} } namespace legacy { namespace v2 { 
int w();
} } namespace acme { namespace v2 { 

}}