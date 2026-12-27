"""The two advisory ignore lists must not drift apart."""

import tomllib
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[3]
# "Unmaintained" notices: cargo audit only warns about them, so it needs no ignore.
DENY_ONLY = {"RUSTSEC-2026-0543"}


def load(relative: str) -> dict:
    return tomllib.loads((REPO_ROOT / relative).read_text(encoding="utf-8"))


class AdvisoryIgnoreTests(unittest.TestCase):
    def test_cargo_audit_and_cargo_deny_ignore_the_same_advisories(self) -> None:
        audit = set(load(".cargo/audit.toml")["advisories"]["ignore"])
        deny = {entry["id"] for entry in load("deny.toml")["advisories"]["ignore"]}
        self.assertEqual(DENY_ONLY - deny, set(), "stale DENY_ONLY entry")
        self.assertEqual(deny - DENY_ONLY, audit)


if __name__ == "__main__":
    unittest.main()
