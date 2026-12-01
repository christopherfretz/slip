namespace std {
class type_info {
public:
    const char* name() const noexcept { return "T"; }
};
}
namespace legacy { struct Item {}; }
const char* get_name() { return typeid(legacy::Item).name(); }
