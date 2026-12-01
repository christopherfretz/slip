namespace std {
class type_info {
public:
    const char* name() const noexcept { return "T"; }
};
}
extern "C" void* dlsym(void*, const char*);
namespace legacy { struct Widget { int x; }; }
const char* inspect() {
    const char* s = "legacy::Widget";
    const char* pf = __PRETTY_FUNCTION__;
    const char* tn = typeid(legacy::Widget).name();
    void* p = dlsym(nullptr, "legacy_widget");
    return p ? tn : (s[0] ? pf : tn);
}
