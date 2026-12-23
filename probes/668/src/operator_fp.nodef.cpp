struct V{ double d; }; constexpr double operator+(V a,V b){ return a.d*b.d; }
template<class T> struct X{ static const int m=V{1e300}+V{1e300}>sizeof(T)?3:4; };
int main(){ return 30+int(X<int>::m); }
