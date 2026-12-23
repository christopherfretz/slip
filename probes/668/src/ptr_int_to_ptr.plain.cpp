struct X{ static const int m=reinterpret_cast<int*>(sizeof(int))!=nullptr?3:4; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
