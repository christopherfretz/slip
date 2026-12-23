template<class T> struct X{ static const int m=__builtin_isnormal(double(sizeof(T)))?3:4; };
int main(){ return 30+int(X<int>::m); }
