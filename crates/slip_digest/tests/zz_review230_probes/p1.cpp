namespace { extern "C" int p1_anon_fn() { return 1; } }
namespace outer { inline namespace v1 { extern "C" int p1_inl_fn() { return 2; } } }
namespace outer { namespace { extern "C" int p1_anon_in_ns() { return 3; } } }
int p1_use() { return p1_anon_fn() + outer::p1_inl_fn() + outer::p1_anon_in_ns(); }
