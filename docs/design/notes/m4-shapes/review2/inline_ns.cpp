// Inline namespaces: the moved block's `inline namespace v1` lands in an acme whose dependency
// already declares a non-inline acme::v1: the reopening cannot be inline.
namespace acme { namespace v1 { struct Other {}; } }      // dependency
#ifdef POST
namespace acme { inline namespace v1 { struct S {}; } }
#else
namespace legacy { inline namespace v1 { struct S {}; } }
#endif
