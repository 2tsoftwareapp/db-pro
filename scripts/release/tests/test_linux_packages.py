"""release.yml must install every library ci.yml links the GPUI app against."""

import re
import unittest
from pathlib import Path

WORKFLOWS = Path(__file__).resolve().parents[3] / ".github" / "workflows"


def dev_packages(name):
    """One set of `-dev` packages per `apt-get install` command in a workflow."""
    text = (WORKFLOWS / name).read_text(encoding="utf-8").replace("\\\n", " ")
    commands = re.findall(r"apt-get install -y(.*)", text)
    sets = [{word for word in line.split() if word.endswith("-dev")} for line in commands]
    return [packages for packages in sets if packages]


class LinuxPackagesTest(unittest.TestCase):
    def test_release_installs_what_ci_installs(self):
        required = set().union(*dev_packages("ci.yml"))
        release = dev_packages("release.yml")

        self.assertTrue(release)
        for packages in release:
            self.assertEqual(required - packages, set())


if __name__ == "__main__":
    unittest.main()
