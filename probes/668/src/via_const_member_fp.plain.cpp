template<class T> struct N{ static const int v=sizeof(T)*1e308>1?3:4; };
template<class T> const int N<T>::v;
struct X{ static const int m=N<int>::v+0; };
const int X::m;
int rd();
int a=rd();
int rd(){ return int(*&X::m); }
int main(){ return a*10+int(X::m); }
