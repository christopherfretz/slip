09 §7 U1: when no entity reached through `using namespace legacy;` moves,
the directive is left untouched and no `using namespace acme;` is inserted.
Pre-image: read-only `legacy::dep == 1` reached through `using namespace legacy;`;
owned mover `legacy::mine == 2` referenced only by qualified name.
Post-image: `using namespace legacy;` untouched, `dep` kept, `legacy::mine`
becomes `acme::mine`. Wrong edit: inserting `using namespace acme;` unnecessarily.
