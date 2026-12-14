# Changelog

All notable changes to rustpad are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[semantic versioning](https://semver.org/).

## [0.1.2] - 2026-12-14

### Fixed

- PKGBUILD package version now matches the release tag.

## [0.1.1] - 2026-12-14

### Fixed

- PKGBUILD now enters the versioned source directory produced by the release
  tarball, so `makepkg` works from a downloaded release.

## [0.1.0] - 2026-12-14

First release: a native GTK4 text editor in Rust.

### Added

- Tabbed editing with per-tab path, encoding and dirty state.
- Session restore, recent files and an active-tab restore.
- Atomic saves (temporary file, fsync, rename) and configurable autosave.
- Encoding detection and preservation: UTF-8, UTF-16 LE/BE via BOM, and a
  Windows-1252 fallback, with BOM preservation.
- Line-ending detection, normalization and restoration (LF, CRLF, CR).
- GtkSourceView 5 syntax highlighting with 183 languages and a searchable
  language picker in the status bar.
- 48 color schemes, including Catppuccin Mocha, Dracula, Nord, Graphite,
  Colloid, Ayu Dark, Omni, DarkKnight, Blue Mood, ZeroCode Dark and the gedit
  theme collection, plus dark mode.
- Search and replace with match-case and regular expressions.
- Status bar with cursor position, file path, encoding and line ending.
- Preferences for font family and size, word wrap, line numbers, current-line
  highlight, right margin, auto-indent, spaces instead of tabs, tab width,
  autosave, dark mode, color scheme and plugin enablement.
- Print support with syntax highlighting and headers/footers.
- Fullscreen, zoom in/out/reset and a full menu bar with keyboard accelerators.
- Plugin system with a Rust trait API, 12 built-in plugins (42 commands) and a
  Preferences checklist to enable or disable each one.
- External script plugins discovered from JSON manifests, running on a worker
  thread with a 10 second timeout and a JSON stdin/stdout protocol.
- Application icon, desktop entry, GPL-2.0-or-later license, Arch PKGBUILD,
  GitHub Actions CI and a GitHub Pages site.

### Known limitations

- The GUI layer is not covered by automated tests; core logic is.
- Encoding detection is best-effort.
- Autosave only applies to documents with a file path.
- No split view, LSP integration or dynamic native plugin loading.

[0.1.0]: https://github.com/cybercoretech/rustpad/releases/tag/v0.1.0
[0.1.1]: https://github.com/cybercoretech/rustpad/releases/tag/v0.1.1
[0.1.2]: https://github.com/cybercoretech/rustpad/releases/tag/v0.1.2
