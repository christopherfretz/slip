constexpr int f(int n){ return n==5?throw 1:n; }
template<class T> struct X{ static const int m=f(sizeof(T)); };
int main(){ return 30+int(X<int>::m); }
