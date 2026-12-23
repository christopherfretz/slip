template<class T> struct X{ static const int m=sizeof(T)==4?3:2147483647+int(sizeof(T)); };
int main(){ return 30+int(X<int>::m); }
