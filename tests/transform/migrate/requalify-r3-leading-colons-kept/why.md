09 §6.2 R3: a leading `::` on a qualified name is preserved when R3 respells
the qualifier, even when the destination root is not shadowed.
Pre-image: owned `legacy::Mine == 5`, referenced as `::legacy::Mine`.
Post-image: `::legacy::Mine` becomes `::acme::Mine` (leading `::` kept).
Wrong edit: dropping the leading `::` violates R3's spelling rule.
