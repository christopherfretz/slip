template<class T> struct X{ static const int m=__builtin_add_overflow_p(2147483647,int(sizeof(T)),0)?3:4; };
int main(){ return 30+int(X<int>::m); }
