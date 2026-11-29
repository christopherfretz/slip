namespace legacy {
constexpr int mine = 4;
}
constexpr const char *tag = "legacy::mine";
static_assert(legacy::mine == 4);
static_assert(tag[0] == 'l');
