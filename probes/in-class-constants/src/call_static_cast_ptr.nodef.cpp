struct P{}; struct Q:P{ int v=3; }; constexpr Q q{}; constexpr int f(const P* p){ return static_cast<const Q*>(p)->v; }
template<class T> struct X{ static const int m=f(&q)+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
