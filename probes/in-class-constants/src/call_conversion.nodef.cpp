struct R{ int v; constexpr operator int() const{ return v; } };
template<class T> struct X{ static const int m=R{int(sizeof(T))}; };
int main(){ return 30+int(X<int>::m); }
