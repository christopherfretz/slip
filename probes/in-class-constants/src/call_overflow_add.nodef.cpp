constexpr int f(int n){ return 2147483647+n<0?3:4; }
template<class T> struct X{ static const int m=f(sizeof(T)); };
int main(){ return 30+int(X<int>::m); }
