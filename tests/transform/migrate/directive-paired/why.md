09 §7 U1, §5.4: when `using namespace legacy;` reaches both a stayer and a
mover, the movers' view is declared before it post-image, and no post-directive
token is captured, U1 pairs `using namespace acme;` immediately after it (rank 2).
Pre-image: read-only `legacy::dep == 1` and owned `legacy::mine == 2` both
reached through `using namespace legacy;`.
Post-image: `using namespace acme;` inserted on its own line after `using
namespace legacy;`; both `dep` and `mine` stay unqualified.
