template<class T> struct X{ static const int m=__builtin_bswap32(sizeof(T))>>24; };
int main(){ return 30+int(X<int>::m); }
