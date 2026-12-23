struct X{ static const int m=1.0/(int(sizeof(int))-4)>1?3:4; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
