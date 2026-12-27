# Findings

- A zero-length file reads as an empty database; it counts as damaged when backups exist.
- A journal left beside a restored database would be replayed into it, so it is renamed too.
- A locked or unreadable file is not treated as damage.
