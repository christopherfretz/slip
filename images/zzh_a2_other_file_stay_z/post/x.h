#include "p.h"
namespace acme {
extern "C++" {
template struct P<int>;
}

} namespace legacy { 
struct Z { int v; };
} namespace acme { 

}
