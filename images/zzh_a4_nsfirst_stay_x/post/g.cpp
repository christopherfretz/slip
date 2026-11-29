#include "x.h"
namespace acme {

} namespace legacy { 
extern int x;
} namespace acme { 

int g() { extern int x; return x; }
int h2() { return 0; }
}
