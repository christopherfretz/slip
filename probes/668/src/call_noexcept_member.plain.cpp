template<class T> struct N{ static constexpr int g(){ return sizeof(T); } };
struct X{ static const int m=N<int>::g(); };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
