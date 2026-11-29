#if defined(OWN_G)
#else
#define OWN_G 1
namespace NS { struct T { int v; }; }
#endif
namespace xns { int tail(); }
