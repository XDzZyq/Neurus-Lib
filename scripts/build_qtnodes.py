#!/usr/bin/env python3
"""Build, install and smoke-test the desktop QtNodes static packages.

Run with the matching Qt toolchain on CMAKE_PREFIX_PATH and Qt's bin directory
on PATH. The desktop producer scripts call this after shaderc and ADS; it can
also be run on its own to rebuild only QtNodes.
"""

from pathlib import Path
import subprocess
import sys


def run(*args: str) -> None:
    print("+ " + " ".join(map(str, args)), flush=True)
    subprocess.run(args, check=True)


def main() -> int:
    if sys.platform not in ("win32", "darwin"):
        raise SystemExit("QtNodes prebuilts support Windows and macOS only; Linux is headless")
    platform = "windows" if sys.platform == "win32" else "macos"
    root = Path(__file__).resolve().parent.parent
    output = root / "prebuilt" / platform / "qtnodes"
    generator = (["-G", "Visual Studio 17 2022", "-A", "x64"]
                 if platform == "windows" else
                 ["-G", "Ninja", "-DCMAKE_OSX_ARCHITECTURES=arm64"])
    run("git", "-C", str(root), "submodule", "update", "--init", "--depth", "1", "src/qtnodes")
    previous_stamp = None
    for config in ("Release", "Debug"):
        build = root / "build" / f"_qtnodes_{platform}_{config.lower()}"
        build_type = [f"-DCMAKE_BUILD_TYPE={config}"] if platform == "macos" else []
        run("cmake", "-S", str(root / "scripts/qtnodes_standalone"), "-B", str(build),
            *generator, *build_type, f"-DCMAKE_INSTALL_PREFIX={output}",
            "-DCMAKE_INSTALL_LIBDIR=lib")
        run("cmake", "--build", str(build), "--config", config, "--parallel")
        stamp = (build / "build_info.txt").read_text(encoding="utf-8")
        if previous_stamp is not None and stamp != previous_stamp:
            raise SystemExit("QtNodes Debug and Release compatibility stamps disagree")
        previous_stamp = stamp
        run("cmake", "--install", str(build), "--config", config)

    # Consume only the installed package, including exported static definitions,
    # Qt dependencies and resources, for both runtime configurations.
    for config in ("Release", "Debug"):
        build = root / "build" / f"_qtnodes_smoke_{platform}_{config.lower()}"
        build_type = [f"-DCMAKE_BUILD_TYPE={config}"] if platform == "macos" else []
        run("cmake", "-S", str(root / "scripts/qtnodes_smoke"), "-B", str(build),
            *generator, *build_type,
            f"-DQtNodes_DIR={output / 'lib/cmake/QtNodes'}")
        run("cmake", "--build", str(build), "--config", config, "--parallel")
        run("ctest", "--test-dir", str(build), "-C", config, "--output-on-failure",
            "--no-tests=error")
    print(f"QtNodes Debug + Release built and tested: {output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
