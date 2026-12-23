int g=3; constexpr int f(int n){ return n==4?g:n; }
template<class T> struct X{ static const int m=f(sizeof(T)); };
template<class T> const int X<T>::m;
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
