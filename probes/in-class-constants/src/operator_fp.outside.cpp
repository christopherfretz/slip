struct V{ double d; }; constexpr double operator+(V a,V b){ return a.d*b.d; }
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=V{1e300}+V{1e300}>sizeof(T)?3:4;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
