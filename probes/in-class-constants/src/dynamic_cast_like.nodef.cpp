struct P{ virtual int g() const{ return 3; } }; struct Q:P{}; constexpr Q q{};
template<class T> struct X{ static const int m=q.g()+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
