#!/usr/bin/env python3
"""Builds and checks Stirro's Linux packages: a tarball and a .deb (docs/LINUX.md, "Packages").

    python3 scripts/package-linux.py                        # local build: dist/linux/<version>-local/
    python3 scripts/package-linux.py --mode tagged --tag v0.6.0
    python3 scripts/package-linux.py --skip-build           # reuse linux/target/release/stirro

Tagged mode requires a clean checkout and the tag on HEAD matching release.json (the same rule as
scripts/release.py). Packages are not signed; the manifest says so and SHA256SUMS-linux-<arch> lists
every file. GTK 4.14, VTE 0.76, Git and tmux come from the system (the .deb depends on them).

Every package is checked after it is written: the tarball is extracted and its binary runs
`--version`; the .deb is inspected and extracted, and its binary must be byte-identical.
"""
import argparse
import gzip
import hashlib
import importlib.util
import io
import json
import os
import pathlib
import platform
import shutil
import subprocess
import sys
import tarfile
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
APP_ID = "io.github.s96abrar.Stirro"
ICON_SIZES = (32, 48, 64, 128, 256, 512)
DEB_DEPENDS = "libc6 (>= 2.39), libgtk-4-1 (>= 4.14), libvte-2.91-gtk4-0 (>= 0.76), git"
DEB_RECOMMENDS = "tmux"
DEB_SUGGESTS = "gh"
ARCHES = {"x86_64": ("x86_64", "amd64"), "aarch64": ("aarch64", "arm64"), "arm64": ("aarch64", "arm64")}


def run(*args, cwd=None, capture=True):
    result = subprocess.run(args, cwd=cwd, check=True, text=True, capture_output=capture)
    return result.stdout.strip() if capture else ""


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def validate_tag(tag, version):
    spec = importlib.util.spec_from_file_location("stirro_release", ROOT / "scripts" / "release.py")
    release = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(release)
    release.validate_tag(tag, version, ROOT)


def icons(source, destination):
    """Writes hicolor PNG icons from the 1024 px master with Pillow, or ImageMagick when Pillow is missing."""
    try:
        from PIL import Image
    except ImportError:
        Image = None
    converter = shutil.which("magick") or shutil.which("convert")
    if Image is None and converter is None:
        raise SystemExit("Install Pillow (python3-pil) or ImageMagick to render the icons.")
    for size in ICON_SIZES:
        target = destination / f"{size}x{size}" / "apps" / f"{APP_ID}.png"
        target.parent.mkdir(parents=True, exist_ok=True)
        if Image is not None:
            with Image.open(source) as image:
                image.convert("RGBA").resize((size, size), Image.LANCZOS).save(target, optimize=True)
        else:
            run(converter, str(source), "-resize", f"{size}x{size}", f"PNG32:{target}")


def stage(tree, binary, version):
    """The installed layout under `tree` (a prefix: bin/ and share/)."""
    (tree / "bin").mkdir(parents=True)
    shutil.copy2(binary, tree / "bin" / "stirro")
    os.chmod(tree / "bin" / "stirro", 0o755)
    share = tree / "share"
    for folder, name in (("applications", f"{APP_ID}.desktop"), ("metainfo", f"{APP_ID}.metainfo.xml")):
        (share / folder).mkdir(parents=True)
        shutil.copy2(ROOT / "linux" / "packaging" / name, share / folder / name)
    icons(ROOT / "Resources" / "AppIcon.png", share / "icons" / "hicolor")
    docs = share / "doc" / "stirro"
    docs.mkdir(parents=True)
    shutil.copy2(ROOT / "LICENSE", docs / "LICENSE")
    shutil.copy2(ROOT / "docs" / "LINUX.md", docs / "LINUX.md")
    for notice in ("LINUX-RUST-CRATES.md", "LINUX-SYSTEM-LIBRARIES.md"):
        shutil.copy2(ROOT / "Notices" / notice, docs / notice)
    for path in tree.rglob("*"):
        os.chmod(path, 0o755 if path.is_dir() or path.name == "stirro" else 0o644)
    metainfo = (share / "metainfo" / f"{APP_ID}.metainfo.xml").read_text(encoding="utf-8")
    if f'<release version="{version}"' not in metainfo:
        raise SystemExit(f"linux/packaging/{APP_ID}.metainfo.xml has no <release> for {version}; add one.")


def deterministic_tar(source_dir, top, output, epoch):
    """A gzip tarball with sorted entries, root ownership and a fixed time, so rebuilds compare equal."""
    entries = sorted(source_dir.rglob("*"))

    def normalise(info):
        info.uid = info.gid = 0
        info.uname = info.gname = "root"
        info.mtime = epoch
        return info

    buffer = io.BytesIO()
    with tarfile.open(fileobj=buffer, mode="w", format=tarfile.PAX_FORMAT) as archive:
        archive.add(source_dir, arcname=top, recursive=False, filter=normalise)
        for path in entries:
            archive.add(path, arcname=f"{top}/{path.relative_to(source_dir)}", recursive=False, filter=normalise)
    with open(output, "wb") as raw, gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=epoch, compresslevel=9) as compressed:
        compressed.write(buffer.getvalue())


def build_deb(tree, output, version, deb_arch, epoch):
    with tempfile.TemporaryDirectory(prefix="stirro-deb-") as scratch:
        root = pathlib.Path(scratch) / "root"
        shutil.copytree(tree, root / "usr")
        control = root / "DEBIAN"
        control.mkdir()
        size = sum(path.stat().st_size for path in (root / "usr").rglob("*") if path.is_file()) // 1024
        (control / "control").write_text(
            "\n".join(
                [
                    "Package: stirro",
                    f"Version: {version}",
                    f"Architecture: {deb_arch}",
                    "Maintainer: Stirro contributors <noreply@github.com>",
                    f"Installed-Size: {size}",
                    f"Depends: {DEB_DEPENDS}",
                    f"Recommends: {DEB_RECOMMENDS}",
                    f"Suggests: {DEB_SUGGESTS}",
                    # The package had the app's old name up to 0.5.0. Installing this one removes it.
                    "Conflicts: grove (<< 0.6)",
                    "Replaces: grove (<< 0.6)",
                    "Section: devel",
                    "Priority: optional",
                    "Homepage: https://github.com/s96Abrar/stirro",
                    "Description: Git worktree and persistent terminal for every coding task",
                    " Stirro gives each coding task its own Git worktree and terminal tabs that keep",
                    " running in tmux after you quit, and shows which worktree waits for your input.",
                    "",
                ]
            ),
            encoding="utf-8",
        )
        sums = []
        for path in sorted((root / "usr").rglob("*")):
            if path.is_file():
                sums.append(f"{hashlib.md5(path.read_bytes()).hexdigest()}  {path.relative_to(root)}")
        (control / "md5sums").write_text("\n".join(sums) + "\n", encoding="utf-8")
        for path in [root, *root.rglob("*")]:
            os.utime(path, (epoch, epoch), follow_symlinks=False)
        env = dict(os.environ, SOURCE_DATE_EPOCH=str(epoch))
        subprocess.run(["dpkg-deb", "--root-owner-group", "-Zxz", "--build", str(root), str(output)], check=True, env=env, capture_output=True)


def check_tarball(path, top, binary_hash, version):
    with tempfile.TemporaryDirectory(prefix="stirro-tar-check-") as scratch:
        with tarfile.open(path) as archive:
            for member in archive.getmembers():
                if member.name != top and not member.name.startswith(top + "/"):
                    raise SystemExit(f"tarball entry outside {top}/: {member.name}")
                if member.issym() or member.islnk() or member.isdev():
                    raise SystemExit(f"tarball has a link or device: {member.name}")
            archive.extractall(scratch, filter="data")
        extracted = pathlib.Path(scratch) / top
        for required in ("bin/stirro", f"share/applications/{APP_ID}.desktop", f"share/metainfo/{APP_ID}.metainfo.xml", f"share/icons/hicolor/256x256/apps/{APP_ID}.png", "share/doc/stirro/LICENSE"):
            if not (extracted / required).is_file():
                raise SystemExit(f"tarball is missing {required}")
        if sha256(extracted / "bin" / "stirro") != binary_hash:
            raise SystemExit("the tarball's binary differs from the built one")
        output = run(str(extracted / "bin" / "stirro"), "--version")
        if output != f"Stirro {version} for Linux":
            raise SystemExit(f"unexpected --version output: {output!r}")


def check_deb(path, binary_hash, version, deb_arch):
    info = run("dpkg-deb", "--field", str(path), "Package", "Version", "Architecture")
    expected = f"Package: stirro\nVersion: {version}\nArchitecture: {deb_arch}"
    if info != expected:
        raise SystemExit(f"unexpected .deb fields:\n{info}")
    contents = run("dpkg-deb", "--contents", str(path))
    for required in ("./usr/bin/stirro", f"./usr/share/applications/{APP_ID}.desktop", f"./usr/share/icons/hicolor/512x512/apps/{APP_ID}.png"):
        if required not in contents:
            raise SystemExit(f".deb is missing {required}")
    if "root/root" not in contents.splitlines()[0]:
        raise SystemExit(".deb files must be owned by root")
    with tempfile.TemporaryDirectory(prefix="stirro-deb-check-") as scratch:
        run("dpkg-deb", "-x", str(path), scratch)
        if sha256(pathlib.Path(scratch) / "usr" / "bin" / "stirro") != binary_hash:
            raise SystemExit("the .deb's binary differs from the built one")


def optional_validators(tree):
    """desktop-file-validate and appstreamcli, when installed (CI installs them)."""
    results = {}
    desktop = tree / "share" / "applications" / f"{APP_ID}.desktop"
    metainfo = tree / "share" / "metainfo" / f"{APP_ID}.metainfo.xml"
    if shutil.which("desktop-file-validate"):
        run("desktop-file-validate", str(desktop))
        results["desktop-file-validate"] = "passed"
    if shutil.which("appstreamcli"):
        run("appstreamcli", "validate", "--no-net", "--pedantic", str(metainfo))
        results["appstreamcli"] = "passed"
    return results


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--mode", choices=["local", "tagged"], default="local")
    parser.add_argument("--tag", default=os.environ.get("GITHUB_REF_NAME", ""))
    parser.add_argument("--skip-build", action="store_true", help="reuse linux/target/release/stirro")
    parser.add_argument("--output", type=pathlib.Path, help="output folder (default dist/linux/<version>[-local])")
    args = parser.parse_args()
    if platform.system() != "Linux":
        raise SystemExit("scripts/package-linux.py builds the Linux packages and needs Linux. On macOS use scripts/release.py.")
    if not shutil.which("dpkg-deb"):
        raise SystemExit("dpkg-deb is required (sudo apt install dpkg).")
    version = json.loads((ROOT / "release.json").read_text(encoding="utf-8"))["version"]
    tagged = args.mode == "tagged"
    if tagged:
        validate_tag(args.tag, version)
    machine = platform.machine().lower()
    if machine not in ARCHES:
        raise SystemExit(f"unsupported architecture: {machine}")
    arch, deb_arch = ARCHES[machine]
    commit = run("git", "-C", str(ROOT), "rev-parse", "HEAD")
    epoch = int(os.environ.get("SOURCE_DATE_EPOCH") or run("git", "-C", str(ROOT), "log", "-1", "--format=%ct"))
    dirty = bool(run("git", "-C", str(ROOT), "status", "--porcelain"))
    if not args.skip_build:
        subprocess.run(["cargo", "build", "--release", "--locked"], cwd=ROOT / "linux", check=True)
    binary = ROOT / "linux" / "target" / "release" / "stirro"
    if not binary.is_file():
        raise SystemExit(f"missing {binary}; build it with: cd linux && cargo build --release --locked")
    output = args.output or ROOT / "dist" / "linux" / (version if tagged else f"{version}-local")
    if output.exists() and any(output.iterdir()):
        raise SystemExit(f"{output} already has files; move them aside or remove them first.")
    output.mkdir(parents=True, exist_ok=True)
    binary_hash = sha256(binary)
    top = f"stirro-{version}-linux-{arch}"
    with tempfile.TemporaryDirectory(prefix="stirro-stage-") as scratch:
        tree = pathlib.Path(scratch) / top
        stage(tree, binary, version)
        validators = optional_validators(tree)
        tarball = output / f"{top}.tar.gz"
        deb = output / f"stirro_{version}_{deb_arch}.deb"
        deterministic_tar(tree, top, tarball, epoch)
        build_deb(tree, deb, version, deb_arch, epoch)
    check_tarball(tarball, top, binary_hash, version)
    check_deb(deb, binary_hash, version, deb_arch)
    files = [tarball, deb]
    sums = output / f"SHA256SUMS-linux-{arch}"
    sums.write_text("".join(f"{sha256(path)}  {path.name}\n" for path in files), encoding="utf-8")
    manifest = {
        "kind": "tagged" if tagged else "local",
        "version": version,
        "architecture": arch,
        "commit": commit,
        "dirtyCheckout": dirty,
        "sourceDateEpoch": epoch,
        "signed": False,
        "requires": {"gtk4": ">= 4.14", "vte-2.91-gtk4": ">= 0.76", "git": "any", "tmux": "recommended"},
        "validators": validators,
        "files": {path.name: {"sha256": sha256(path), "bytes": path.stat().st_size} for path in files},
    }
    (output / f"linux-manifest-{arch}.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(f"PASS: Linux packages in {output.relative_to(ROOT) if output.is_relative_to(ROOT) else output}")
    for path in [*files, sums]:
        print(f"  {path.name}")


if __name__ == "__main__":
    sys.exit(main())
