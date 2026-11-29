int g(int);
namespace std { class type_info; }
const std::type_info& f() { g(1); return typeid(long); }
