"""release.yml must install every Linux build dependency ci.yml links the GPUI app against."""

import re
import unittest
from pathlib import Path

WORKFLOWS = Path(__file__).resolve().parents[3] / ".github" / "workflows"
# CI-only utilities installed alongside build deps that release builds do not need.
CI_ONLY_TOOLS = {"ripgrep"}


def parse_build_packages(text):
    """Return one set of build packages per `apt-get install` command that installs `-dev` deps."""
    joined = text.replace("\\\n", " ")
    commands = re.findall(r"apt-get\s+install\b([^\n;&|]*)", joined)
    sets = []
    for line in commands:
        packages = {
            word for word in line.split() if word and not word.startswith("-")
        }
        if any(pkg.endswith("-dev") for pkg in packages):
            sets.append(packages - CI_ONLY_TOOLS)
    return sets


def build_packages(name):
    return parse_build_packages((WORKFLOWS / name).read_text(encoding="utf-8"))


class LinuxPackagesTest(unittest.TestCase):
    def test_release_installs_what_ci_installs(self):
        required = set().union(*build_packages("ci.yml"))
        release = build_packages("release.yml")

        self.assertIn("pkg-config", required)
        self.assertTrue(release)
        for packages in release:
            self.assertEqual(required - packages, set())

    def test_parser_handles_flag_spellings_and_non_dev_tools(self):
        sample = """
          sudo apt-get install --yes --no-install-recommends \\
            libdbus-1-dev pkg-config ripgrep
          sudo apt-get install -qq -y libwayland-dev pkg-config
          sudo apt-get install -y postgresql-client
        """
        parsed = parse_build_packages(sample)
        self.assertEqual(
            parsed,
            [
                {"libdbus-1-dev", "pkg-config"},
                {"libwayland-dev", "pkg-config"},
            ],
        )


if __name__ == "__main__":
    unittest.main()
