template<class T> struct X{ static const int m=int(__builtin_inf())+0*sizeof(T)==5?4:3; };
int main(){ return 30+int(X<int>::m); }
