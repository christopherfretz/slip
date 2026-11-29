
namespace n { struct S {}; }
template <class T>
auto dep_add(T a, n::S b) {
    return a + b;
}
