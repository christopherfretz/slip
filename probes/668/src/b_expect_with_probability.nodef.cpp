template<class T> struct X{ static const int m=__builtin_expect_with_probability(sizeof(T),4,0.9); };
int main(){ return 30+int(X<int>::m); }
