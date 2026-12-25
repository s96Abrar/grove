"""Policy for the Linux workflows (docs/LINUX.md, "CI"; docs/RELEASING.md).

- linux.yml and release.yml pin every action to a full commit SHA, the same SHA ci.yml uses for that action.
- The Swift container is pinned by digest.
- Every cargo build, test, clippy, run or check in linux.yml, scripts/check-linux.sh and the package script is --locked.
- The Rust toolchain in linux/rust-toolchain.toml matches every one the workflows install.
- linux.yml checks x86_64 and arm64, requires the Wayland run, and can be reused (workflow_call).
- release.yml: the macOS release still needs quality (ci.yml); the Linux packages are attached only by a
  linux-release job that needs quality, linux-quality (linux.yml) and the macOS release, in tagged mode.
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


def main():
    errors = []
    linux = read(".github/workflows/linux.yml")
    ci = read(".github/workflows/ci.yml")
    release = read(".github/workflows/release.yml")

    ci_pins = dict(re.findall(r"uses:\s*([\w./-]+)@([0-9a-f]{40})", ci))
    for name, text in (("linux.yml", linux), ("release.yml", release)):
        for reference in re.findall(r"uses:\s*(\S+)", text):
            if reference.startswith("./.github/workflows/"):
                continue
            match = re.fullmatch(r"([\w./-]+)@([0-9a-f]{40})", reference)
            if not match:
                errors.append(f"{name}: {reference} is not pinned to a full commit SHA")
                continue
            action, sha = match.groups()
            if action in ci_pins and ci_pins[action] != sha:
                errors.append(f"{name}: {action} is pinned to {sha}, but ci.yml uses {ci_pins[action]}")

    image = re.search(r"image:\s*(\S+)", linux)
    if not image or not re.fullmatch(r"swift:[\w.\-]+@sha256:[0-9a-f]{64}", image.group(1)):
        errors.append("linux.yml: the Swift container must be pinned by sha256 digest")

    scripts = {"linux.yml": linux, "release.yml": release, "scripts/check-linux.sh": read("scripts/check-linux.sh")}
    for name, text in scripts.items():
        for number, line in enumerate(text.splitlines(), 1):
            if re.search(r"(^|&&|;|\|\|)\s*cargo (build|test|clippy|run|check|fetch|metadata)\b", line.strip()) and "--locked" not in line:
                errors.append(f"{name}:{number}: cargo call without --locked: {line.strip()}")
    if '"cargo", "build", "--release", "--locked"' not in read("scripts/package-linux.py"):
        errors.append("scripts/package-linux.py must build with --locked")

    toolchain = re.search(r'channel\s*=\s*"([^"]+)"', read("linux/rust-toolchain.toml"))
    installed = re.findall(r"rustup toolchain install (\S+)", linux + release)
    if not toolchain or not installed or any(version != toolchain.group(1) for version in installed):
        errors.append("linux.yml and release.yml must install the Rust version from linux/rust-toolchain.toml")

    if "contents: read" not in linux or "contents: write" in linux:
        errors.append("linux.yml must grant only contents: read")
    for job in ("linux-preview:", "swift-shared-checks:"):
        if job not in linux:
            errors.append(f"linux.yml is missing the {job.rstrip(':')} job")
    for needle, why in (("ubuntu-24.04-arm", "the arm64 runner"), ("workflow_call:", "workflow_call (release.yml reuses it)"), ("STIRRO_REQUIRE_WAYLAND: '1'", "the required Wayland run"), ("weston", "Weston")):
        if needle not in linux:
            errors.append(f"linux.yml must include {why}")

    if "uses: ./.github/workflows/ci.yml" not in release or "needs: quality\n" not in release:
        errors.append("release.yml: the macOS release must still need quality from ci.yml")
    linux_release = release.split("  linux-release:", 1)[1] if "  linux-release:" in release else ""
    if "uses: ./.github/workflows/linux.yml" not in release or "linux-quality:" not in release:
        errors.append("release.yml must reuse linux.yml as linux-quality")
    if "needs: [quality, linux-quality, release]" not in linux_release:
        errors.append("release.yml: linux-release must need quality, linux-quality and release")
    if "package-linux.py --mode tagged" not in linux_release:
        errors.append("release.yml: linux-release must build in tagged mode")
    if "gh release create" in linux_release:
        errors.append("release.yml: linux-release attaches to the macOS release; it must not create one")

    if errors:
        print("\n".join(errors))
        return 1
    print("PASS: workflow policy (Linux)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
