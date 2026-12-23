template<class T> struct X{ static const int m=4+(-int(sizeof(T)/4)>>1); };
int main(){ return 30+int(X<int>::m); }
