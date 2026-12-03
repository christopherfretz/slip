#pragma clang diagnostic ignored "-Wattributes"
#pragma clang diagnostic ignored "-Wunknown-attributes"
namespace [[maybe_unused]] legacy { int abs2(int); }
namespace [[vendor::thing]] legacy { int abs3(int); }
namespace legacy __attribute__((unused)) { int abs4(int); }
namespace legacy __attribute__((some_unknown_thing)) { int abs5(int); }
