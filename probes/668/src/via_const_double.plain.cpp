const double g=1e308*10;
struct X{ static const int m=g>sizeof(int)?3:4; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
