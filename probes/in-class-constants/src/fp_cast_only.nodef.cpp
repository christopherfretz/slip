template<class T> struct X{ static const int m=double(sizeof(T))==4?3:4; };
int main(){ return 30+int(X<int>::m); }
