namespace acme {
namespace d {
struct A { int v; };
#include "lopen.h"
struct Y { int v; };
struct Q { int v; };
#include "lclose.h"
}

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
