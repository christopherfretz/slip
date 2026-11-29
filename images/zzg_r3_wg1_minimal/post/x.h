namespace acme {
#include "lopen.h"
struct Y { int v; };

} namespace legacy { 
struct Q { int v; };
} namespace acme { 

#include "lclose.h"
}
