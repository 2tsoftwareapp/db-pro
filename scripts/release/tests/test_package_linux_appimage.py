"""Regression tests for Linux AppImage packaging and release checksums."""

from pathlib import Path
import os
import stat
import subprocess
import tempfile
import unittest

REPO_ROOT = Path(__file__).resolve().parents[3]
PACKAGE_APPIMAGE = REPO_ROOT / "scripts" / "release" / "package-linux-appimage.sh"
WRITE_CHECKSUMS = REPO_ROOT / "scripts" / "release" / "write-checksums.sh"


def make_stub_appimagetool(directory: Path, inspect_dir: Path) -> Path:
    """Create a stub appimagetool that verifies AppDir layout and writes a dummy AppImage."""
    tool = directory / "appimagetool"
    tool.write_text(
        f"""#!/usr/bin/env bash
set -euo pipefail
if [[ "${{ARCH:-}}" != "x86_64" ]]; then
    echo "expected ARCH=x86_64, got '${{ARCH:-}}'" >&2
    exit 1
fi
if [[ "${{1:-}}" != "--no-appstream" ]]; then
    echo "expected --no-appstream flag, got '${{1:-}}'" >&2
    exit 1
fi
appdir="$2"
out="$3"
cp -R "${{appdir}}" "{inspect_dir}/captured.AppDir"
printf 'APPIMAGE-STUB\\n' > "${{out}}"
""",
        encoding="utf-8",
    )
    tool.chmod(0o755)
    return tool


class PackageLinuxAppImageTests(unittest.TestCase):
    def test_packages_expected_appdir_layout_and_outputs_path(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            fake_bin = tmp_path / "db-pro-gpui"
            fake_bin.write_text("#!/usr/bin/env bash\necho ok\n", encoding="utf-8")
            fake_bin.chmod(0o755)

            out_dir = tmp_path / "dist"
            inspect_dir = tmp_path / "inspect"
            inspect_dir.mkdir()
            stub_tool = make_stub_appimagetool(tmp_path, inspect_dir)

            env = os.environ.copy()
            env["APPIMAGETOOL"] = str(stub_tool)

            result = subprocess.run(
                ["bash", str(PACKAGE_APPIMAGE), "0.1.0", str(fake_bin), str(out_dir)],
                capture_output=True,
                text=True,
                env=env,
                check=False,
            )
            self.assertEqual(result.returncode, 0, result.stderr)

            expected_path = (out_dir / "db-pro-v0.1.0-linux-x86_64.AppImage").resolve()
            self.assertEqual(Path(result.stdout.strip()).resolve(), expected_path)
            self.assertTrue(expected_path.is_file())
            self.assertTrue(expected_path.stat().st_mode & stat.S_IXUSR)

            captured = inspect_dir / "captured.AppDir"
            self.assertTrue((captured / "AppRun").is_file())
            self.assertTrue((captured / "AppRun").stat().st_mode & stat.S_IXUSR)
            self.assertIn("db-pro-gpui", (captured / "AppRun").read_text(encoding="utf-8"))
            self.assertTrue((captured / "usr" / "bin" / "db-pro-gpui").is_file())
            self.assertTrue((captured / "db-pro.desktop").is_file())
            self.assertIn("Exec=db-pro-gpui", (captured / "db-pro.desktop").read_text(encoding="utf-8"))
            self.assertTrue((captured / "db-pro.png").is_file())
            self.assertTrue((captured / ".DirIcon").is_symlink())
            self.assertTrue((captured / "usr" / "share" / "licenses" / "db-pro" / "LICENSE").is_file())
            self.assertTrue((captured / "usr" / "share" / "licenses" / "db-pro" / "THIRD_PARTY_NOTICES.md").is_file())
            self.assertTrue((captured / "usr" / "share" / "doc" / "db-pro" / "README-INSTALL.txt").is_file())

    def test_rejects_invalid_version_and_missing_binary(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            bad_ver = subprocess.run(
                ["bash", str(PACKAGE_APPIMAGE), "not-a-version", str(tmp_path / "bin"), str(tmp_path / "dist")],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(bad_ver.returncode, 0)
            self.assertIn("::error::", bad_ver.stderr)

            missing_bin = subprocess.run(
                ["bash", str(PACKAGE_APPIMAGE), "0.1.0", str(tmp_path / "missing"), str(tmp_path / "dist")],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertNotEqual(missing_bin.returncode, 0)
            self.assertIn("::error::", missing_bin.stderr)

    def test_write_checksums_includes_appimage(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            dist = Path(tmp)
            expected_files = [
                "db-pro-v0.1.0.cdx.json",
                "db-pro-v0.1.0-linux-x86_64.AppImage",
                "db-pro-v0.1.0-linux-x86_64.tar.gz",
                "db-pro-v0.1.0-macos-arm64.tar.gz",
                "db-pro-v0.1.0-windows-x86_64.zip",
            ]
            for name in expected_files:
                (dist / name).write_text(f"payload:{name}\n", encoding="utf-8")

            checksums_file = dist / "SHA256SUMS.txt"
            result = subprocess.run(
                ["bash", str(WRITE_CHECKSUMS), "0.1.0", str(dist), str(checksums_file)],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(result.returncode, 0, result.stderr)
            lines = [line for line in checksums_file.read_text(encoding="utf-8").splitlines() if line]
            self.assertEqual(len(lines), 5)
            for name, line in zip(expected_files, lines):
                self.assertTrue(line.endswith(f"  {name}"), f"unexpected checksum line: {line}")


if __name__ == "__main__":
    unittest.main()
