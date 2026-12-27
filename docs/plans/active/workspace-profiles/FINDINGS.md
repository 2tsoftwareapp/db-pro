# Findings

- A profile from someone else could repoint a connection to collect its stored password, so a moved connection loses its passwords and `env:` references are read only with `--resolve-env`.
- Saved query text is exported as written and may contain secrets typed into SQL.
- SSH profiles referenced by id are not exported.
