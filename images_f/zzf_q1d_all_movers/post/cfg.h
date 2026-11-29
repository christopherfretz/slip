#if V == 1
#define ABSL_NAMESPACE_BEGIN inline namespace lts_1 {
#define ABSL_NAMESPACE_END }
#elif V == 2
#define ABSL_NAMESPACE_BEGIN inline namespace lts_2 {
#define ABSL_NAMESPACE_END }
#else
#define ABSL_NAMESPACE_BEGIN
#define ABSL_NAMESPACE_END
#endif
