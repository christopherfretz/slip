#if defined(OWN_G)
#else
#define OWN_G
namespace NS { struct T { int v; }; }
#endif
namespace xns { int own_tail(); }
