# Multus

A terminal CLI for PDF and image workflows. Split, merge, compress, encrypt,
watermark, reorder pages, and convert images, either through subcommands or an
interactive terminal UI.

Multus ships as a single self-contained binary. There is nothing to install
alongside it: no Ghostscript, no Python, no Rust toolchain.

## Features

| Command | What it does |
| --- | --- |
| `split` | Extract page ranges into separate PDFs |
| `compress` | Shrink a PDF using one of three quality profiles |
| `merge` | Combine several PDFs into one, in the order you give them |
| `encrypt` | Protect a PDF with AES-128 and a password |
| `images-to-pdf` | Build a PDF from one or more images |
| `convert-image` | Convert images to JPG or PNG |
| `watermark` | Stamp diagonal text across a `.pdf` or `.docx` |
| `reorder` | Rebuild a PDF in a new page order |
| `update` | Install the latest release |
| `uninstall` | Remove Multus from this machine |

Password-protected PDFs are rejected with a clear message rather than silently
producing a damaged file.

## Install

The installers download a prebuilt binary from the latest GitHub Release.

### Linux and macOS

```bash
curl -fsSL https://raw.githubusercontent.com/raytrifeno/Multus-CLI/main/scripts/install.sh | bash
```

### Windows (PowerShell)

```powershell
iwr https://raw.githubusercontent.com/raytrifeno/Multus-CLI/main/scripts/install.ps1 -UseBasicParsing | iex
```

The installer picks an install directory that is already on your `PATH` where
possible, and otherwise adds one for you. If your current shell still resolves
an older `multus`, run `hash -r` or open a new terminal.

Both scripts accept options:

| Option | Effect |
| --- | --- |
| `--dry-run` | Print what would happen without changing anything |
| `--ui-mode compact` | Keep the interactive screens on a single column |

To pass them through a pipe, hand them to the shell explicitly:

```bash
curl -fsSL https://raw.githubusercontent.com/raytrifeno/Multus-CLI/main/scripts/install.sh | bash -s -- --dry-run
```

```powershell
& ([scriptblock]::Create((iwr https://raw.githubusercontent.com/raytrifeno/Multus-CLI/main/scripts/install.ps1 -UseBasicParsing))) -DryRun
```

Release assets:

- `multus-linux-x64.tar.gz`
- `multus-macos-x64.tar.gz`
- `multus-macos-arm64.tar.gz`
- `multus-windows-x64.zip`
- `SHA256SUMS.txt`

## Uninstall

```bash
curl -fsSL https://raw.githubusercontent.com/raytrifeno/Multus-CLI/main/scripts/uninstall.sh | bash
```

```powershell
iwr https://raw.githubusercontent.com/raytrifeno/Multus-CLI/main/scripts/uninstall.ps1 -UseBasicParsing | iex
```

You can also run `multus uninstall`, or `multus uninstall --yes` in scripts.

## Usage

Run `multus` with no arguments for the interactive UI, or use a subcommand
directly. Paths in the examples use forward slashes; Windows paths work too.

### Split

```bash
multus split -i document.pdf -p "1-5,8,10-12" -o output/
```

Each comma-separated group becomes its own file. The example above writes three
PDFs: pages 1 to 5, page 8, and pages 10 to 12.

### Compress

```bash
multus compress -i document.pdf -l 2 -o compressed.pdf
```

| Level | Profile | Image handling |
| --- | --- | --- |
| `1` | Light | Downscale above 1600 px, JPEG quality 72 |
| `2` | Balanced (default) | Downscale above 1200 px, JPEG quality 55 |
| `3` | Aggressive | Downscale above 800 px, JPEG quality 32 |

Every level also re-deflates content and font streams at maximum effort and
drops unreachable objects. Level 3 additionally removes the accessibility
structure tree and XMP metadata; text stays selectable either way.

Soft masks are only downscaled, never JPEG encoded, so transparency edges stay
clean. If compression would make the file bigger, the original is copied
through unchanged and the output says so.

### Merge

```bash
multus merge -i chapter1.pdf chapter2.pdf appendix.pdf -o book.pdf
```

Files are merged in the order you list them. In the interactive UI, the order
you arrange in the queue is the order used.

### Encrypt

```bash
multus encrypt -i document.pdf -p "mypassword" -o encrypted.pdf
```

Add `--owner-password` to set a separate owner password. Printing and copying
stay allowed; modification and annotation do not.

### Images to PDF

```bash
multus images-to-pdf -i photo1.jpg photo2.png -o album.pdf
```

Alias: `img2pdf`. One image per page, sized at 72 dpi and scaled down so a page
never exceeds A4. Transparent images are composited onto white.

### Convert image format

```bash
multus convert-image -i logo.png diagram.bmp -f jpg -o converted/
```

Aliases: `imgconvert`, `imgext`. Accepts png, jpg, jpeg, bmp, gif, tif and
tiff; writes jpg or png. Converting to JPG composites transparency onto white,
because JPEG has no alpha channel. With several inputs, `-o` must be a
directory.

### Watermark

```bash
multus watermark -i document.pdf -t "CONFIDENTIAL" -o watermarked.pdf
```

The text is centred, rotated along the page diagonal, scaled to fit, and drawn
semi-transparent so the content underneath stays readable. For `.docx` input,
Multus writes a real Word watermark shape into the page header and keeps any
header content that was already there.

### Reorder

```bash
multus reorder -i document.pdf -p "10,1-9" -o reordered.pdf
```

Alias: `eorder`. Pages you do not mention are appended in their original order.

### Update

```bash
multus update
```

Multus checks for a newer release while you run normal commands and prints a
notice when one is available.

## Page selection format

Comma-separated pages and ranges, one-based:

```text
1-5,8,10-12
```

`split` treats each group as a separate output file. `reorder` uses the order
you write, so `10,1-9` moves page 10 to the front.

## Environment variables

| Variable | Default | Effect |
| --- | --- | --- |
| `MULTUS_TUI_ICONS` | `plain` | Set to `nerd` for Nerd Font glyphs |
| `MULTUS_TUI_MOUSE` | on | Set to `0` to disable mouse input |
| `MULTUS_TUI_COMPACT` | off | Set to `1` to force a single-column layout |
| `MULTUS_NO_ALT_SCREEN` | off | Set to `1` to draw inline instead of on the alternate screen |
| `NO_COLOR` | unset | Respected by the install and uninstall scripts |

## Build from source

Requires [Rust](https://rustup.rs/) 1.85 or newer (edition 2024). No system
libraries are needed.

```bash
git clone https://github.com/raytrifeno/Multus-CLI.git
cd Multus-CLI
cargo build --release
cargo test
```

## Project structure

```text
src/
  cli.rs         Argument and subcommand definitions
  main.rs        Entrypoint and command dispatch
  commands/      Thin handlers, one file per user-facing feature
  core/          Reusable document and image logic, no UI ownership
  core/pdf/      PDF operations, one file per feature
  ui/            Terminal UI helpers
  updater/       Version check, update, and uninstall internals
```

## Releasing

Tag pushes matching `v*` trigger the release workflow, which tests, builds all
four targets, generates checksums, and publishes a GitHub Release.

```bash
# bump version in Cargo.toml first
cargo test --locked
git commit -am "Release v1.0.0"
git tag v1.0.0
git push origin main --tags
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md).

## License

[MIT](LICENSE)
