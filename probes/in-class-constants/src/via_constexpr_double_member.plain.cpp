template<class T> struct N{ static constexpr double v=sizeof(T)*0.8; };
struct X{ static const int m=int(N<int>::v); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
