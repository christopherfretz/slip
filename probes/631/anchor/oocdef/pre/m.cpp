#include "d.h"
namespace legacy{ struct E{int v;}; }
struct Q{ static int s; int g(); }; int Q::g(){ return X<int>::m; } int a=next(); int b=next();
int main(){ return a*16+b*4+X<int>::m; }
