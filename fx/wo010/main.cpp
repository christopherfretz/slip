
using size_t = decltype(sizeof(0));
namespace n {
struct Box {
    int x;
    static void* operator new(size_t sz);
    static void operator delete(void* p);
};
}
void f() {
    n::Box* b = new n::Box{1};
    delete b;
}
