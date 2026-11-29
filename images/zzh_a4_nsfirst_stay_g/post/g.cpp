#include "x.h"
namespace acme {
extern int x;

} namespace legacy { 
int g() { extern int x; return x; }
} namespace acme { 

int h2() { return 0; }
}
