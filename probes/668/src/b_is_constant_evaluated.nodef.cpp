template<class T> struct X{ static const int m=__builtin_is_constant_evaluated()?int(sizeof(T))-1:4; };
int main(){ return 30+int(X<int>::m); }
