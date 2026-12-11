# Findings

Source baseline: `7471b00f`.

- P1: Existing connection lifecycle is SQL-only; MongoDB cannot be enabled by a driver enum alone.
- P1: Credential-bearing URI would leak if stored in existing profile fields without dedicated redaction.
- P1: Aggregation can write via stages such as `$out` and `$merge`; read path must reject them.
- P2: Live MongoDB/SRV fixture availability is unverified; runtime gate remains pending.
