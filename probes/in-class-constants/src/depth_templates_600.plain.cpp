template<int N> constexpr int f(){ if constexpr(N==0) return 3; else return f<N-1>(); }
struct X{ static const int m=f<sizeof(int)*150>(); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
