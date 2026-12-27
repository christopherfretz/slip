static_assert([] { return 4; }() == 4);
namespace legacy { int h(int); }
int other() { return legacy::h(0) - 7; }
