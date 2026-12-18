#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."
python3 - <<'PY'
from pathlib import Path
import re
import sys

# Limit the gate to the domain and application surfaces migrated by issue #636.
roots = [
    Path("crates/core/src/domain"),
    Path("crates/app/src"),
    Path("crates/gpui-app/src/saved_tasks"),
]
canonical = Path("crates/core/src/domain/sql_dialect.rs")
csv_escapes = {
    Path("crates/core/src/domain/audit.rs"),
    Path("crates/app/src/result_grid/result_grid_export.rs"),
}
pattern = re.compile(r'format!\s*\(\s*"\\"\{\w*\}\\""\s*[,)]')
csv_expression = r'''format!("\"{}\"", value.replace('"', "\"\""))'''
violations = []

for root in roots:
    for path in root.rglob("*.rs"):
        if path == canonical or "tests" in path.parts:
            continue
        source = path.read_text()
        for match in pattern.finditer(source):
            if path in csv_escapes and source.startswith(csv_expression, match.start()):
                continue
            line = source.count("\n", 0, match.start()) + 1
            violations.append(f"{path}:{line}: use domain::sql_dialect::quote_sql_identifier")

if violations:
    print("\n".join(violations), file=sys.stderr)
    sys.exit(1)
print("SQL identifier quoting check passed")
PY
