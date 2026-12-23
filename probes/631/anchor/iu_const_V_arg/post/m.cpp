#include "d.h"
namespace acme{ struct E{int v;}; }
int k=Def<Tag>::v;
int w(int x=[](int y=vt<1>){return 1;}());
int main(){ return 7+43*k; }