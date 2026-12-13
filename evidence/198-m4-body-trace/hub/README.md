# Hub replay output

Output of `../README.md` at 9ad2ad02d (Kiln 93d449d29), run against a scratch copy of the kept preview store.
Both readers exited successfully. Only the `.trace` files are published: the `.sites` outputs hold local paths.

Result: each of the seven definition-body ranges gets exactly one vote (`votes: 1`), a `Refuse { reason: Other(MacroBody) }`.
That vote comes after `m4 retained unavailable directive replacement` and `m4 spell ... retained=None`.
So this is a retained-projection refusal, not divergent expansion votes. Range 4003-4033 gets the same refusal.
