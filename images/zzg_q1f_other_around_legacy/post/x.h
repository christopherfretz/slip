#include "oopen.h"
namespace legacy {
struct Y { int v; };
}
#include "close.h"
namespace acme {
struct A { int v; };

} namespace legacy { 
int w();
} namespace acme { 

}
