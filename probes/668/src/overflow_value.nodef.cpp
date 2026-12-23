template<class T> struct X{ static const int m=(2147483647+int(sizeof(T)))*0+3; };
int main(){ return 30+int(X<int>::m); }
