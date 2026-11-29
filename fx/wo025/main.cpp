
namespace ns {
struct Base {
    int base_field;
    int base_method() const { return base_field; }
};
struct Derived : Base {
    Derived* self_ptr() { return this; }
    int read() const {
        return base_field + base_method();
    }
};
}
int f(ns::Derived d) {
    return d.base_field + d.base_method();
}
