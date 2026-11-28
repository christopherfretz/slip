09 §6.2 R12: a claim covers the whole written name (qualifier and identifier);
a name whose qualifier (`NS`, tier 2 macro body) and identifier (`mine`, tier 0
file token) lie at different tiers is refused `crossing`.
Pre-image: `#define NS legacy::` combined with file token `mine` in `NS mine`.
Expected refusal: `refuse(crossing)` at `a.cpp:5:28` pinning `legacy::mine`.
Wrong edit: rewriting only part of the name violates R12.
