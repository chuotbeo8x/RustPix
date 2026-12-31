# Changelog

Notable changes to RustPix. Versions follow [Semantic Versioning](https://semver.org/).

## Unreleased

### Added
- Update inside the app: Settings → Check for updates → Update. RustPix downloads the new version, checks its signature, replaces itself and reopens. Your settings stay. Version 0.3.0 and older still need one manual download.

### Fixed
- The Windows ZIP no longer contains `config.json`, so extracting a new version over an old one keeps your settings.

## 0.3.0 - 2026-12-31

### Added
- macOS app for Apple silicon and Intel (macOS 11 or later).
- Crop documents tool: finds an ID card, passport, license, bank card or page in a photo, straightens it and saves JPG, PNG or PDF. Works offline, many photos at once. When it is not certain, it asks you to check the four corners. PDFs can be arranged on A4 for printing, with cards in their real size.
- Clean SVG tool: clean many files, a folder or pasted code, compare before and after, and copy the result as SVG, HTML or React.
- The release ZIP includes the full license text of every bundled library.

### Fixed
- Background removal works again: the app can now load its AI model.
- Compressing some SVG files no longer distorts the drawing.
- SVG files that are cut short now report an error instead of saving a broken file.

### Changed
- PNG compression is faster and files are slightly smaller.

### Security
- A crafted SVG with a very large number of attributes no longer freezes the app (RUSTSEC-2026-0194).
- More hidden scripts in SVG styles and animations are removed.

## 0.2.0 - 2026-12-18

### Added
- AI Studio: background removal and upscaling that run on your computer after a one-time model download.
- More offline image tools, grouped by purpose.
- Zoom and compare controls in the before and after view.

### Changed
- Watch Folder, the HTTP API and the main window each keep their own preset and output folder.

## 0.1.0 - 2026-12-15

First public release.

[Compare all versions on GitHub](https://github.com/chuotbeo8x/RustPix/releases)
