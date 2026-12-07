#!/usr/bin/env python3
"""Build and verify the glsl-lang C ABI archive for the current release platform."""

import json
from pathlib import Path
import shutil
import subprocess
import sys


TARGETS = {
    "win32": ("windows", "x86_64-pc-windows-msvc"),
    "darwin": ("macos", "aarch64-apple-darwin"),
    "linux": ("linux", "x86_64-unknown-linux-gnu"),
}


def run(*args: str) -> None:
    print("+ " + " ".join(map(str, args)), flush=True)
    subprocess.run(args, check=True)


def capture(*args: str) -> str:
    return subprocess.run(args, check=True, capture_output=True, text=True).stdout.strip()


def collect_licenses(root: Path, manifest: Path, output: Path) -> None:
    """Carry available dependency notices and their SPDX expressions in the archive."""
    metadata = json.loads(capture("cargo", "metadata", "--locked", "--format-version", "1",
                                  "--manifest-path", str(manifest)))
    destination = output / "licenses"
    destination.mkdir(parents=True, exist_ok=True)
    packages = []
    for package in metadata["packages"]:
        package_dir = Path(package["manifest_path"]).parent
        texts = [p for p in package_dir.iterdir()
                 if p.is_file() and p.name.upper().startswith(("LICENSE", "COPYING", "NOTICE"))]
        if not texts and package_dir.is_relative_to(root / "src/glsl-lang"):
            texts = [p for p in (root / "src/glsl-lang").glob("LICENSE*") if p.is_file()]
        target = destination / f"{package['name']}-{package['version']}"
        if texts:
            target.mkdir(exist_ok=True)
            for text in texts:
                shutil.copy2(text, target / text.name)
        packages.append({"name": package["name"], "version": package["version"],
                         "license": package.get("license"),
                         "notices": [p.name for p in texts]})
    shutil.copy2(root / "LICENSE", destination / "Neurus-Lib-LICENSE")
    (destination / "packages.json").write_text(
        json.dumps(packages, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def main() -> int:
    if sys.platform not in TARGETS:
        raise SystemExit("glsl-lang prebuilts support Windows x64, macOS arm64 and Linux x64")
    platform, target = TARGETS[sys.platform]
    compiler = capture("rustc", "-vV")
    host = next((line.removeprefix("host: ") for line in compiler.splitlines()
                 if line.startswith("host: ")), "")
    if host != target:
        raise SystemExit(f"This producer requires Rust host {target}, found {host}")
    root = Path(__file__).resolve().parent.parent
    manifest = root / "scripts/glsl_lang_bridge/Cargo.toml"
    build = root / "build" / f"_glsl_lang_{platform}"
    output = root / "prebuilt" / platform / "glsl-lang"
    run("git", "-C", str(root), "submodule", "update", "--init", "src/glsl-lang")
    run("cargo", "build", "--release", "--locked", "--manifest-path", str(manifest),
        "--target-dir", str(build))
    archive = "neurus_glsl_lang.lib" if platform == "windows" else "libneurus_glsl_lang.a"
    (output / "lib").mkdir(parents=True, exist_ok=True)
    (output / "include").mkdir(exist_ok=True)
    shutil.copy2(build / "release" / archive, output / "lib" / archive)
    shutil.copy2(manifest.parent / "include/neurus_glsl_lang.h", output / "include/neurus_glsl_lang.h")
    revision = capture("git", "-C", str(root / "src/glsl-lang"), "rev-parse", "HEAD")
    (output / "build_info.txt").write_text(
        f"bridge_abi=1\nsource_revision={revision}\nrustc={compiler.splitlines()[0]}\ntarget={target}\n",
        encoding="utf-8")
    collect_licenses(root, manifest, output)

    generator = (["-G", "Visual Studio 17 2022", "-A", "x64"] if platform == "windows"
                 else ["-G", "Ninja"])
    architecture = ["-DCMAKE_OSX_ARCHITECTURES=arm64"] if platform == "macos" else []
    for config in ("Release", "Debug"):
        smoke = root / "build" / f"_glsl_lang_smoke_{platform}_{config.lower()}"
        build_type = [] if platform == "windows" else [f"-DCMAKE_BUILD_TYPE={config}"]
        run("cmake", "-S", str(root / "scripts/glsl_lang_smoke"), "-B", str(smoke),
            *generator, *architecture, *build_type,
            f"-DNEURUS_GLSL_PREFIX={output}")
        run("cmake", "--build", str(smoke), "--config", config, "--parallel")
        run("ctest", "--test-dir", str(smoke), "-C", config, "--output-on-failure",
            "--no-tests=error")
    print(f"glsl-lang C ABI archive built and tested: {output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
