struct R{ int v; constexpr operator int() const{ return v; } };
template<class T> struct X{ static const int m=R{int(sizeof(T))}; };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
