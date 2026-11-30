# Neurus-Lib

This repository is the dependency root for Neurus. All third-party sources are
pinned as submodules under `src/`; there are no other source trees here.

QtNodes is pinned under `src/qtnodes` and precompiled for the Windows and macOS
GUI toolchains. Linux is headless and ships shaderc only.

## Prebuilt libraries

To obtain the prebuilt shaderc, docking and QtNodes libraries, run

```
python scripts/fetch_prebuilt.py
```

to download the prebuilt libraries for the current commit of this repository.
The download is verified against the release's `.sha256` before anything is
extracted.

## Producing the prebuilt libraries

The producer builds run in CI (`.github/workflows/build-libs.yml`). Every push
to `main` builds shaderc and the stamped qtadvanceddocking and QtNodes archives
from the pinned `src/` submodules and publishes a GitHub release tagged `lib-<sha12>`,
where `sha12` is the first 12 hex digits of the commit built. Pull requests run
the same build as a check without publishing — the archives are uploaded as
workflow artifacts only. Each release carries:

- `windows-x64.zip` and `macos-arm64.tar.gz`, each holding its platform
  directory at the archive root (`windows/…`, `macos/…`), so either archive
  extracts straight into `prebuilt/`;
- a `<archive>.sha256` checksum next to each archive;
- a `manifest.json` recording the built commit, the pinned source submodule
  SHAs, and the ADS and QtNodes compatibility stamps.

`fetch_prebuilt.py` resolves the release for the commit that is checked out, so
the prebuilt libraries always match the pinned sources.

## QtNodes desktop packages

The desktop producer scripts build QtNodes automatically (unless `-AdsOnly` /
`--ads-only` is requested). To rebuild just QtNodes, with Qt on
`CMAKE_PREFIX_PATH` and its `bin` directory on `PATH`, run:

```
python scripts/build_qtnodes.py
```

CI uses Qt 6.11.1 and C++20, matching Neurus and ADS. Both Debug and Release are
static libraries, installed together under `prebuilt/<platform>/qtnodes/`:

- `lib/QtNodes.lib` and `lib/QtNodesd.lib` on Windows x64;
- `lib/libQtNodes.a` and `lib/libQtNodesd.a` on macOS arm64;
- public headers under `include/` and the exported `QtNodes::QtNodes` CMake
  target under `lib/cmake/QtNodes/`;
- `build_info.txt` with `qt_version`, `cxx_standard` and `compiler`. The release
  manifest records these in `qtnodes_stamp` for each desktop platform.

Consumers can use `find_package(QtNodes CONFIG REQUIRED)` with the package
prefix on `CMAKE_PREFIX_PATH`. The exported target supplies `NODE_EDITOR_STATIC`
and Qt dependencies. Consumers must match the stamped Qt version and C++ standard.
This repository produces the package; switching Neurus from its current source
build to the prebuilt package is a separate consumer change.

Every desktop producer build compiles and runs `scripts/qtnodes_smoke` against
the installed package in both configurations, using Qt's offscreen platform.
This checks CMake exports, linking, scene/view construction and static resources.
PR CI also runs the dependency downloader and manifest unit tests. PR artifacts
contain the packages; release publication happens only after a merge to `main`.
