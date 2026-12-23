template<class T> constexpr int vt=sizeof(T);
struct X{ static const int m=vt<int>; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
