struct R{ int v; constexpr R(int n):v(n){} };
template<class T> struct X{ static const int m=R(sizeof(T)).v; };
int main(){ return 30+int(X<int>::m); }
