template<class T> struct X{ static const int m=__builtin_expect(sizeof(T),4); };
int main(){ return 30+int(X<int>::m); }
