template<int... I> struct Q{ static const int v=(I+...); };
struct X{ static const int m=Q<1,2>::v+0*sizeof(int); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
