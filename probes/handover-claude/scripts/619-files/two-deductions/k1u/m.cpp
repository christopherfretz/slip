template <class T> concept C = sizeof(T) > 0;
namespace legacy {
struct Q { int v; };
template <C T> struct M { T *t; };


}

using namespace legacy;
M a{(Q *)nullptr}; M b{(Q *)nullptr};
int main() { return a.t == b.t ? 7 : 1; }
