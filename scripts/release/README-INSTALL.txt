DB Pro 0.1.0 - portable build
=============================

This archive contains a portable, unsigned build of the DB Pro desktop
application (native binary). No installer is provided for v0.1.

Contents by platform
--------------------
macOS   : "DB Pro.app" - run it from this folder or drag it to Applications.
Windows : db-pro-native.exe
Linux   : db-pro-gpui (tar.gz) or db-pro-v<version>-linux-x86_64.AppImage

Every archive also contains LICENSE and THIRD_PARTY_NOTICES.md at its root.

Running it
----------
macOS   : open "DB Pro.app". The build is unsigned and not notarized, so
          Gatekeeper warns on first launch: right-click the app, choose
          "Open", then confirm. This build is for Apple Silicon (arm64) only.
Windows : run db-pro-native.exe. The build is unsigned, so SmartScreen may
          warn on first launch ("More info" > "Run anyway").
Linux   : make the file executable if needed (chmod +x db-pro-gpui or
          chmod +x db-pro-v<version>-linux-x86_64.AppImage) and run it.
          Requires an X11 or Wayland session with a working OpenGL driver,
          and a D-Bus Secret Service provider (for example gnome-keyring) to
          store connection secrets.

First run
---------
DB Pro keeps its workspace state (connections, saved queries, query history,
open tabs, settings) in a data directory chosen at startup, in this order:

  1. DB_PRO_DATA_DIR, when set to a non-empty value; it is used as-is.
  2. An existing ".db-pro-data" directory next to the directory the app is
     started from, so existing installs and developer checkouts keep their
     data where it already is.
  3. The per-user application data directory:
       macOS   : ~/Library/Application Support/DB Pro
       Windows : %APPDATA%\DB Pro
       Linux   : $XDG_DATA_HOME/db-pro (or ~/.local/share/db-pro)
  4. Otherwise, a ".db-pro-data" directory next to the directory the app is
     started from.

Optional external tools
-----------------------
PostgreSQL backup and restore shell out to "pg_dump" and "pg_restore", and SSH
tunnels use the system "ssh" client. Install them separately if you need those
features.

Licensing
---------
DB Pro is licensed under the MIT License; the full text is in LICENSE next to
this note. Third-party material (including the bundled Inter interface font,
which is under the SIL Open Font License 1.1) is recorded in
THIRD_PARTY_NOTICES.md. The "DB Pro" name and logos are not covered by the MIT
grant.

Verification
------------
SHA256SUMS.txt in the release lists the SHA-256 checksum of this archive.
Verify the download before running it:

  macOS/Linux : shasum -a 256 <archive>        (or: sha256sum <archive>)
  Windows     : Get-FileHash <archive> -Algorithm SHA256
