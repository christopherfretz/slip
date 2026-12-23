constexpr int f(int n){ return n-1; }
template<class T> struct N{ enum{ v=f(sizeof(T)) }; };
template<class T> struct X{ static const int m=N<T>::v+0; };
int main(){ return 30+int(X<int>::m); }
