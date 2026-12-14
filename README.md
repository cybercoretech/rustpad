# 📝 rustpad

<img src="data/icons/hicolor/scalable/apps/io.github.rustpad.svg" width="96" alt="rustpad icon"> 

A fast, native text editor written in **Rust** with **GTK4**, **GtkSourceView 5** and **Relm4** &mdash; inspired by [Mousepad](https://gitlab.xfce.org/apps/mousepad) and [Xed](https://github.com/linuxmint/xed).

rustpad is a small, hackable editor: tabbed documents, syntax highlighting, color schemes, multiple encodings, search & replace, printing, autosave and a compile-time plugin registry.

## 📸 Screenshots

| Light | Dark |
|---|---|
| ![rustpad light](docs/screenshots/rustpad-light.png) | ![rustpad-dark](docs/screenshots/rustpad-dark.png) |

## ✨ Features

### 📂 Files & documents
- Tabbed editing with per-tab dirty state
- Session restore and recent-files menu
- Atomic saves (temp file + fsync + rename)
- Configurable autosave for documents with a path
- Encoding detection and preservation: UTF-8, UTF-16 (LE/BE via BOM), Windows-1252 fallback
- BOM preservation and line-ending detection/normalization (LF, CRLF, CR)
- Print support with syntax highlighting and headers/footers

### 🎨 Editing
- GtkSourceView syntax highlighting with a searchable language picker in the status bar
- 48 color schemes out of the box (30 from the gedit theme collection, 10 rustpad originals, 8 GtkSourceView built-ins), plus automatic dark mode
- Word wrap, line numbers, current-line highlight and right margin
- Auto-indent and “insert spaces instead of tabs”
- Configurable tab width and font family/size
- Search & replace with match-case and regular expressions
- Zoom in/out/reset

### 🧩 Plugins
Two plugin layers:
- **Built-in Rust plugins** (compile-time): 12 plugins covering word counts, case conversion, line and text cleanup, JSON/base64, numbers, code helpers, generators, Markdown, paths and more.
- **External script plugins** (runtime): JSON manifests plus executables loaded from your data directory. See [`docs/plugins.md`](docs/plugins.md).
- Every plugin can be enabled or disabled from the **Plugins** checklist in Preferences.

## 🖥️ Tech stack

| Layer | Choice |
|---|---|
| Language | Rust (edition 2024) |
| UI framework | [Relm4](https://relm4.org/) 0.11 |
| Toolkit | GTK4 |
| Editor widget | GtkSourceView 5 |
| Persistence | JSON state file via Serde |

## 🎨 Syntax highlighting & themes

rustpad uses **GtkSourceView 5** for highlighting and bundles its own language
and style data in `data/`, prepended to the library's search paths at startup.

### 🗣️ Languages
- **183 languages** available: 172 specs from [ThiefMD's custom GtkSourceView languages](https://github.com/ThiefMD/custom-gtksourceview-languages) plus GtkSourceView's own.
- The language is guessed from the file name when you open a file.
- The status bar has a searchable language picker, and each tab keeps its own language.
- Specs load from `data/languages/`.

### 🌈 Color schemes
**48 schemes** are selectable in Preferences:

| Source | Count | Examples |
|---|---|---|
| gedit theme collection | 30 | zenburn, oblivion, railscasts, dusk |
| rustpad originals | 10 | Catppuccin Mocha, Dracula, Nord, Graphite, Colloid, Ayu Dark, Omni, DarkKnight, Blue Mood, ZeroCode Dark |
| GtkSourceView built-ins | 8 | Adwaita, Adwaita-dark, classic, tango |

"Follow dark mode" is the default: dark mode selects `Adwaita-dark` and asks GTK
for a dark UI, while light mode uses `Adwaita`. Picking an explicit scheme
overrides that choice. Schemes load from `data/styles/`.

### 🔎 Checking bundled data

```bash
cargo run -- --check-data
```

Expected output:

```
languages: 183
schemes: 48
external plugins: 0
plugins total: 12
```

`external plugins` depends on what you have installed; `plugins total` includes the external ones.

Lookup order: `$XDG_DATA_HOME/rustpad`, then `/usr/share/rustpad`, then the
repository's `data/` directory in development builds. See
[`data/README.md`](data/README.md) for provenance and licenses.

## 🚀 Build & run

Prerequisites: a Rust toolchain and GTK4/GtkSourceView 5 development files.

On Arch Linux:

```bash
sudo pacman -S --needed base-devel gtk4 gtksourceview5 libadwaita
```

Then:

```bash
git clone https://github.com/cybercoretech/rustpad.git
cd rustpad
cargo run
```

Run the tests:

```bash
cargo test
```

On Arch Linux you can also build and install the package with the included `PKGBUILD`:

```bash
cd rustpad
makepkg -si
```

That installs the binary, desktop entry, app icon, and the bundled themes and languages under `/usr/share/rustpad`.

## ⌨️ Keyboard shortcuts

| Shortcut | Action |
|---|---|
| `Ctrl+N` | New tab |
| `Ctrl+O` | Open file |
| `Ctrl+S` | Save |
| `Ctrl+Shift+S` | Save as |
| `Ctrl+W` | Close tab |
| `Ctrl+Q` | Quit |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Undo / redo |
| `Ctrl+X` / `Ctrl+C` / `Ctrl+V` | Cut / copy / paste |
| `Ctrl+A` | Select all |
| `Ctrl+F` / `Ctrl+H` | Find / replace |
| `Ctrl+P` | Print |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` | Zoom in / out / reset |
| `Ctrl+,` | Preferences |
| `F11` | Fullscreen |
| `Esc` | Close search bar |

## 🗂️ Project layout

```
rustpad/
├── src/
│   ├── main.rs          # Relm4 app model, view and update loop
│   ├── document.rs      # documents, encodings, line endings, data paths
│   ├── plugins.rs       # plugin API, built-ins, external plugin protocol
│   └── storage.rs       # preferences and session persistence
├── data/
│   ├── icons/           # hicolor app icon
│   ├── io.github.rustpad.desktop
│   ├── languages/       # bundled GtkSourceView language specs
│   └── styles/          # bundled GtkSourceView color schemes
├── docs/
│   ├── plugins.md       # plugin manifest and protocol reference
│   └── screenshots/     # README images
├── examples/
│   └── plugins/shout/   # example external plugin
├── .github/workflows/   # CI (fmt, clippy, tests)
├── PKGBUILD
├── LICENSE
├── CHANGELOG.md
├── Cargo.toml
└── README.md
```

Per-user state (recent files, session, preferences) lives in:

```
~/.config/rustpad/state.json
```

## 🔌 Plugins

rustpad has two plugin layers.

### Built-in Rust plugins

Implement the `Plugin` trait and register it in `load_plugins()`:

```rust
struct MyPlugin;

impl Plugin for MyPlugin {
    fn info(&self) -> PluginInfo {
        PluginInfo {
            name: "My Plugin".to_string(),
            description: "What it does".to_string(),
            version: "1.0".to_string(),
        }
    }

    fn commands(&self) -> Vec<PluginCommand> {
        vec![builtin_command("my-command", "Do Something", my_command)]
    }
}

fn my_command(context: &PluginContext) {
    // context.buffer, context.view, context.window,
    // context.path and context.sender are available
}
```

Bundled built-ins:

| Plugin | Commands |
|---|---|
| Word Count | Count Words |
| Transform | Uppercase / Lowercase Selection, Open Selection in New Tab |
| Line Tools | Sort, Reverse, Deduplicate, Trim Trailing Whitespace |
| Data Tools | Format / Minify JSON, Base64 Encode / Decode |
| Insert Tools | Insert Date and Time |
| Case Tools | snake_case, kebab-case, camelCase, PascalCase, Title Case |
| Text Tools | Remove Blank Lines, Collapse Spaces, Strip HTML, URL Encode / Decode, HTML Escape / Unescape, Extract URLs / Emails |
| Number Tools | Sum, Increment, Decrement Numbers |
| Code Tools | Toggle // Comment, Duplicate / Delete Line, Join Lines, Indent / Unindent |
| Generators | Insert UUID, Insert Lorem Ipsum |
| Markdown Tools | Toggle Checkbox, Wrap in Code Fence |
| Path Tools | Insert File Path, Insert File Name |

Enable or disable any plugin from **Preferences > Plugins**; the Tools menu updates immediately and the choice is saved.

### External script plugins

Drop a manifest and an executable into `~/.local/share/rustpad/plugins`. rustpad sends one JSON request on stdin and reads one JSON reply from stdout, on a worker thread with a 10 second timeout.

```json
{
  "name": "Shout",
  "commands": [
    { "id": "shout", "label": "Shout Document", "script": "shout.py" }
  ]
}
```

A ready-to-install example lives in [`examples/plugins/shout`](examples/plugins/shout), and the full manifest and protocol reference is in [`docs/plugins.md`](docs/plugins.md).

External plugins run as your user with your permissions, so install only scripts you trust.

## ⚠️ Limitations

- Encoding detection is best-effort; unusual legacy encodings may be read as Windows-1252.
- Autosave only applies to documents that already have a file path.
- No split view, LSP integration or dynamic plugin loading (yet).
- The gedit-derived schemes were written for older GtkSourceView versions; they were only mechanically normalized, so some may look plain.
- The GUI layer is not exercised by automated tests; core file/encoding/state logic is.

## 📄 License

rustpad is licensed under the **GNU General Public License v2.0 or later**. See [LICENSE](LICENSE).

Bundled third-party data keeps its own terms: the GtkSourceView language specs are LGPL-2.1-or-later, and the gedit theme collection is attributed in [`data/README.md`](data/README.md).

## 🙏 Credits

- Inspired by **Mousepad** (Xfce) and **Xed** (Linux Mint).
- Theme collection: [mig/gedit-themes](https://github.com/mig/gedit-themes).
- Language specs: [ThiefMD/custom-gtksourceview-languages](https://github.com/ThiefMD/custom-gtksourceview-languages).
- Built on the excellent [GTK4](https://www.gtk.org/), [GtkSourceView](https://gitlab.gnome.org/GNOME/gtksourceview) and [Relm4](https://relm4.org/) projects.
