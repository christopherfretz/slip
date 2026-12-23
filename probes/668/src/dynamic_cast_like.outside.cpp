struct P{ virtual int g() const{ return 3; } }; struct Q:P{}; constexpr Q q{};
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=q.g()+0*sizeof(T);
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
