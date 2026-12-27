template <class T> concept C = sizeof(T) > 0;
namespace legacy {
struct Q { int v; };
template <C T> struct M { T *t; };
M a{(Q *)nullptr};
int g() { return a.t == nullptr ? 7 : 1; }
}
int main() { return legacy::g(); }
