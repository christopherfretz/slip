struct P{}; struct Q:P{ int v=3; }; constexpr Q q{}; constexpr int f(const P* p){ return static_cast<const Q*>(p)->v; }
template<class T> struct X{ static const int m; };
template<class T> const int X<T>::m=f(&q)+0*sizeof(T);
int rd();
int a=rd();
int rd(){ return int(*&X<int>::m); }
int main(){ return a*10+int(X<int>::m); }
