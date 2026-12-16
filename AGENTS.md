# Stilltype contributor notes

Stilltype is a native Rust desktop app for reading books through typing practice. Keep the reading, typing, accessibility, and local-library experience central to changes.

## Project boundaries

- The Rust application is in `src/`; `Cargo.toml` and `Cargo.lock` define the build.
- Keep user books and app data local. Never add sample books, user data, or machine-specific paths to the repository.
- `fonts/` contains bundled fonts and their SIL Open Font License texts. Keep those license texts with the font files.
- Piper, espeak-ng, Poppler, downloaded voices, AppImage staging, and build outputs are external or generated assets. Do not commit them.
- The AppImage build downloads third-party binaries. Keep their source and license information clear in release documentation.

## Changes and releases

- Preserve the existing `0.1.0` package version until a deliberate release decision changes it.
- Keep `Cargo.lock` committed for reproducible application builds.
- Do not claim a platform or packaging path is tested unless it was actually run.
- Do not change or delete the user's library as part of development or release work.
- Stilltype is licensed under GPL-3.0-or-later; retain the upstream licenses for bundled fonts and dependencies.
