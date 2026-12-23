template<class T> struct X{ static const int m=(3<<int(sizeof(T)*8-1))<0?3:4; };
int main(){ return 30+int(X<int>::m); }
