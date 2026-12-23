template<class T> struct X{ static const int m=sizeof(T)+0.5>4?3:4; };
int main(){ return 30+int(X<int>::m); }
