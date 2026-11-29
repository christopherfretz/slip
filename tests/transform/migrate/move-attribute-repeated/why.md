09 §5.1: reopened headers are built by copying the opening's own header ranges
with the root name token replaced, so namespace attributes such as
`[[gnu::visibility("default")]]` are preserved on every reopened header.
Pre-image: `namespace [[gnu::visibility("default")]] legacy` with `m1`, `s`
(pinned by S3), `m2`.
Post-image: both wrap halves repeat `[[gnu::visibility("default")]]`. Dropping
the attribute would change the visibility recorded in the digest.
