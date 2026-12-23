struct R{ double v=1e308; double w=v*10; };
struct X{ static const int m=R().w>sizeof(int)?3:4; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
