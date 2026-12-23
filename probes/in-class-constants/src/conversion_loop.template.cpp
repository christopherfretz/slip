struct R{ int v; constexpr operator int() const{ int r=0; for(int i=0;i<v;++i) ++r; return r?3:4; } };
template<class T> struct X{ static const int m=R{int(sizeof(T)/4*300000)}; };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
