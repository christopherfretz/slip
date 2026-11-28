09 §6.2 R12: a claim covers the whole written name (qualifier and identifier);
a name whose qualifier (`NS`, tier 2 macro body) and identifier (`mine`, tier 0
file token) lie at different tiers is refused `crossing` where it needs an edit,
while an expansion needing no edit (`NS dep`) is silent.
Pre-image: `#define NS legacy::` expanded on mover `mine` and stayer `dep`.
Expected refusal: `refuse(crossing)` at `a.cpp:6:28` pinning `legacy::mine`.
Wrong edit: editing `#define NS acme::` in the body breaks `NS dep`.
