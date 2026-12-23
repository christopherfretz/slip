template<class T> struct X{ static const int m=double(sizeof(T))>1.0?3:4; };
int main(){ return 30+int(X<int>::m); }
