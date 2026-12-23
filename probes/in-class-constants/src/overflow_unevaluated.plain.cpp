struct X{ static const int m=sizeof(int)==4?3:2147483647+int(sizeof(int)); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
