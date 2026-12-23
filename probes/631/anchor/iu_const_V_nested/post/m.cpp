#include "d.h"
namespace acme{ struct E{int v;}; }
int k=Def<Tag>::v;
struct S{ struct R{ int h=vt<1>; }; int k(int x=vt<1>); };
int main(){ return 7+43*k; }