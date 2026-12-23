struct P{}; struct Q:P{ int v=3; }; constexpr Q q{}; constexpr int f(const P* p){ return static_cast<const Q*>(p)->v; }
struct X{ static const int m=f(&q)+0*sizeof(int); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
