struct X{ static const unsigned m=unsigned(-1)>sizeof(int)?3:4; };
const unsigned X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
