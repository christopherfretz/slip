
namespace n {
struct Inner { int x; };
struct Ptr {
    Inner* p;
    Inner* operator->() const { return p; }
};
}
int f(n::Ptr ptr) {
    return ptr->x;
}
