# Findings

P0: none. P1: none.

P2:
- Remembered values are stored as plain text on disk, like query history.
- A scheduled task whose connection is not active fails with "is not active". This predates
  this change and applies to every SQL task.
- An older build that saves `saved-tasks.json` drops the new `parameters` field.
