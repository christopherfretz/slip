struct P{ virtual int g() const{ return 3; } }; struct Q:P{}; constexpr Q q{};
struct X{ static const int m=q.g()+0*sizeof(int); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
