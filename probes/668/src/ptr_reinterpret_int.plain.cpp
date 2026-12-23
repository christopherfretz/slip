constexpr int g1=1,g2=2; constexpr int ga[4]={1,2,3,4};
struct X{ static const int m=(__UINTPTR_TYPE__)&g1!=0?3+0*sizeof(int):4; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
