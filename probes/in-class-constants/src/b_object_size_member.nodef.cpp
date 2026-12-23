struct O{ char a[3]; }; constexpr O oo{};
template<class T> struct X{ static const int m=__builtin_object_size(oo.a,1)+0*sizeof(T); };
int main(){ return 30+int(X<int>::m); }
