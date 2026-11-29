namespace acme {
template <class T> struct P { T v; P(T a, int) : v(a) {} };
struct Y { int v; };

} namespace legacy { 
int w();
} namespace acme { 

}
