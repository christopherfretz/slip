namespace legacy::a { constexpr int ka() { return 0; } }   // stays
namespace legacy::a { constexpr int ga() { return 1; } }   // moves
namespace NA = legacy::a;
static_assert(NA::ka() + NA::ga() == 1);
