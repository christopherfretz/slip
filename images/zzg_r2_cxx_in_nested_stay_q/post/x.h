namespace acme {
namespace d {
struct A { int v; };
#include "lopen.h"
struct Y { int v; };

} } namespace legacy { namespace d { 
struct Q { int v; };
} } namespace acme { namespace d { 

#include "lclose.h"
}
struct Z { int v; };
}
