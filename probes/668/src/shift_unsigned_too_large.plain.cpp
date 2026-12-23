struct X{ static const int m=(1u<<int(sizeof(int)*8))*0+3; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
