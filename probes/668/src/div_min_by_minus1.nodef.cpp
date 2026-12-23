template<class T> struct X{ static const int m=(-2147483647-1)/-int(sizeof(T)/4)<0?3:4; };
int main(){ return 30+int(X<int>::m); }
