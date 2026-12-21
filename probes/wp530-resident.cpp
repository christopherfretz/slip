namespace acme { inline int* pick(int*){return nullptr;} }
namespace acme { using ::acme::pick; }
namespace legacy { int g(){return 0;} }
