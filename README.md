<p align="center"><img src="assets/icon.png" width="160" alt="TinyWord icon"></p>

# TinyWord

A tiny, fast `.docx` viewer for macOS — for people who receive a Word document now and then
and don't want to keep multi‑gigabyte office suites installed just to read it.

- **Large, readable text.** Adjustable font size (⌘+ / ⌘− / ⌘0) that is remembered between launches,
  so you never have to change your display resolution just to read a document.
- **Serif or sans** reading font (Georgia / Verdana).
- **Light, dark or auto theme** (auto follows the system appearance).
- **Fix typos in place.** Click into the text, correct it, press ⌘S.
- **Formatting is preserved.** On save, only the text you changed is rewritten; every other byte of the
  document — styles, images, tables, headers — is copied unchanged.
- **Small.** ~5 MB app, starts instantly.
- Native macOS menu bar with the usual shortcuts.
- Opens files by double‑click / *Open With* in Finder, drag and drop, or ⌘O.

It is intentionally *not* a word processor: there is no formatting, no layout, and no page view.
Text is shown as plain paragraphs.

## Install

Requires a [Rust toolchain](https://rustup.rs) and macOS 11 or later.

```sh
git clone https://github.com/krisztianlukacs/TinyWord.git
cd TinyWord
./deploy.sh
```

`deploy.sh` builds the app and installs it into `/Applications` (or `~/Applications` if
`/Applications` is not writable). To only build `TinyWord.app` in the project folder, run `./bundle.sh`.

To make TinyWord the default app for `.docx` files: select any `.docx` in Finder → **Get Info** →
**Open with:** TinyWord → **Change All…**

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| ⌘O | Open |
| ⌘S | Save |
| ⇧⌘S | Save As |
| ⌘+ / ⌘− | Larger / smaller text |
| ⌃⇧↑ / ⌃⇧↓ | Larger / smaller text |
| ⌘0 | Reset text size |
| ⌃⌘F | Enter / exit full screen |
| ⌘W / ⌘Q | Close (asks to save unsaved changes) |

All commands are also available in the menu bar (File, Edit, View, Window).

## How editing works

A `.docx` file is a ZIP package; the body text lives in `word/document.xml` as paragraphs (`<w:p>`)
made of runs (`<w:r>`) containing text (`<w:t>`). Word often splits a single word across several
runs, so TinyWord keeps a map from each paragraph's visible text back to its `<w:t>` elements.
When you edit a paragraph it computes the changed range and applies it to exactly those elements.

On save, only modified `<w:t>` elements are rewritten in the original XML, and all other ZIP entries
are copied raw (without recompression). The file is written to a temporary file first and then
atomically renamed over the original.

## Limitations

- Only the main document body is shown — not headers, footers, footnotes or comments.
- Table cells are shown as separate paragraphs.
- New paragraphs, line breaks and tabs cannot be inserted, and existing tabs/line breaks cannot be deleted.
- Legacy `.doc` (Word 97–2003) files are not supported.

## Development

```sh
cargo run --release -- path/to/file.docx
cargo test
```

The app icon is drawn by `assets/make_icon.swift` (`swift assets/make_icon.swift icon.png`).

## License

MIT
