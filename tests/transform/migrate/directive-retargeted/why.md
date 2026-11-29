09 §7 U1: when every entity reached through `using namespace legacy;` moves
and no observer of the file declares a stayer's view of `legacy` before the
directive, U1 retargets the directive in place to `using namespace acme;`.
Pre-image: owned `legacy::mine == 4` reached through `using namespace legacy;`.
Post-image: `using namespace legacy;` replaced by `using namespace acme;`, and
`mine` stays unqualified. Wrong edit: keeping `using namespace legacy;` fails to
compile because `legacy` is no longer declared.
