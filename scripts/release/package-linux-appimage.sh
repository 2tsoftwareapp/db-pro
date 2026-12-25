#!/usr/bin/env bash
#
# Builds the Linux AppImage release artifact: wraps the native GPUI binary,
# desktop entry, icon, install note, and license/notices into
# db-pro-v<version>-linux-x86_64.AppImage using appimagetool.
#
# Usage: package-linux-appimage.sh <version> <binary-path> <output-dir>
#
# Environment:
#   APPIMAGETOOL  Optional path to the appimagetool executable (defaults to
#                 `appimagetool` on PATH).
#
# Progress goes to stderr; the absolute path of the created AppImage is the only
# line written to stdout, so callers can capture it with command substitution.
set -euo pipefail

usage() {
    echo "usage: $(basename "$0") <version> <binary-path> <output-dir>" >&2
}

if [[ $# -ne 3 ]]; then
    usage
    exit 2
fi

version="$1"
binary="$2"
output_dir="$3"

script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
install_note="${script_dir}/README-INSTALL.txt"
repo_root="$(cd "${script_dir}/../.." && pwd)"
desktop_file="${repo_root}/packaging/linux/db-pro.desktop"
icon_file="${repo_root}/packaging/linux/db-pro.png"
license_file="${repo_root}/LICENSE"
notices_file="${repo_root}/THIRD_PARTY_NOTICES.md"

if [[ ! "${version}" =~ ^[0-9]+\.[0-9]+\.[0-9]+([.-][0-9A-Za-z.]+)?$ ]]; then
    echo "::error::invalid version '${version}'" >&2
    exit 1
fi
if [[ ! -f "${binary}" ]]; then
    echo "::error::binary not found: ${binary}" >&2
    exit 1
fi
if [[ ! -f "${desktop_file}" ]]; then
    echo "::error::desktop entry not found: ${desktop_file}" >&2
    exit 1
fi
if [[ ! -f "${icon_file}" ]]; then
    echo "::error::icon not found: ${icon_file}" >&2
    exit 1
fi
if [[ ! -f "${install_note}" ]]; then
    echo "::error::install note not found: ${install_note}" >&2
    exit 1
fi
if [[ ! -f "${license_file}" ]]; then
    echo "::error::license file not found: ${license_file}" >&2
    exit 1
fi
if [[ ! -f "${notices_file}" ]]; then
    echo "::error::third-party notices not found: ${notices_file}" >&2
    exit 1
fi

appimagetool="${APPIMAGETOOL:-}"
if [[ -z "${appimagetool}" ]]; then
    if command -v appimagetool >/dev/null 2>&1; then
        appimagetool="$(command -v appimagetool)"
    else
        echo "::error::appimagetool not found (set APPIMAGETOOL or add appimagetool to PATH)" >&2
        exit 1
    fi
elif [[ ! -x "${appimagetool}" ]]; then
    echo "::error::APPIMAGETOOL is not executable: ${appimagetool}" >&2
    exit 1
fi

staging="$(mktemp -d "${TMPDIR:-/tmp}/db-pro-appimage.XXXXXX")"
cleanup() {
    rm -rf "${staging}"
}
trap cleanup EXIT

appdir="${staging}/DBPro.AppDir"
mkdir -p \
    "${appdir}/usr/bin" \
    "${appdir}/usr/share/applications" \
    "${appdir}/usr/share/icons/hicolor/256x256/apps" \
    "${appdir}/usr/share/licenses/db-pro" \
    "${appdir}/usr/share/doc/db-pro"

cp "${binary}" "${appdir}/usr/bin/db-pro-gpui"
chmod 755 "${appdir}/usr/bin/db-pro-gpui"

cp "${desktop_file}" "${appdir}/db-pro.desktop"
cp "${desktop_file}" "${appdir}/usr/share/applications/db-pro.desktop"

cp "${icon_file}" "${appdir}/db-pro.png"
cp "${icon_file}" "${appdir}/usr/share/icons/hicolor/256x256/apps/db-pro.png"
ln -s "db-pro.png" "${appdir}/.DirIcon"

cp "${license_file}" "${appdir}/usr/share/licenses/db-pro/LICENSE"
cp "${notices_file}" "${appdir}/usr/share/licenses/db-pro/THIRD_PARTY_NOTICES.md"
cp "${install_note}" "${appdir}/usr/share/doc/db-pro/README-INSTALL.txt"

cat > "${appdir}/AppRun" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
HERE="$(dirname "$(readlink -f "$0")")"
export PATH="${HERE}/usr/bin:${PATH}"
exec "${HERE}/usr/bin/db-pro-gpui" "$@"
EOF
chmod 755 "${appdir}/AppRun"

mkdir -p "${output_dir}"
output_dir="$(cd "${output_dir}" && pwd)"
appimage="${output_dir}/db-pro-v${version}-linux-x86_64.AppImage"
rm -f "${appimage}"

ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 \
    "${appimagetool}" --no-appstream "${appdir}" "${appimage}" >&2

if [[ ! -s "${appimage}" ]]; then
    echo "::error::appimagetool did not produce a non-empty AppImage at ${appimage}" >&2
    exit 1
fi
chmod 755 "${appimage}"

echo "AppImage: $(ls -l "${appimage}" | awk '{ print $5" bytes" }')" >&2
if command -v sha256sum >/dev/null 2>&1; then
    echo "SHA256:   $(sha256sum "${appimage}" | awk '{ print $1 }')" >&2
else
    echo "SHA256:   $(shasum -a 256 "${appimage}" | awk '{ print $1 }')" >&2
fi

printf '%s\n' "${appimage}"
