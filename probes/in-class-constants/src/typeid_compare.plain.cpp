#include <typeinfo>
struct X{ static const int m=&typeid(T)==&typeid(int)?3:3; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
