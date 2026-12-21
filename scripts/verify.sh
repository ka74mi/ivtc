#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

target=x86_64-pc-windows-msvc
minimum=1.100.0
prefix="${HOME}/.rust-sandbox"

has_toolchain() {
    local sysroot version
    sysroot="$(rustc --print sysroot 2>/dev/null)" || return 1
    version="$(rustc --version | awk '{print $2}')"
    [ "$(printf '%s\n' "$minimum" "$version" | sort -V | head -n1)" = "$minimum" ] &&
        [ -d "${sysroot}/lib/rustlib/${target}" ] &&
        cargo clippy --version >/dev/null 2>&1 &&
        cargo fmt --version >/dev/null 2>&1 &&
        rustdoc --version >/dev/null 2>&1
}

install_toolchain() {
    pip install --quiet --break-system-packages zstandard
    python3 - "$prefix" "$target" <<'PY'
import hashlib, io, shutil, sys, tarfile, urllib.request, zipfile
from pathlib import Path

import zstandard

prefix, target = Path(sys.argv[1]), sys.argv[2]
staging = prefix.with_name(prefix.name + ".tmp")
base = "https://conda.anaconda.org/conda-forge/"
packages = {
    "linux-64/rust-1.100.1-h7b7a376_0.conda":
        "ae04fd1812ee0bfcfe70837dc31f15f658ccfdc8a134340c89873392b31c9379",
    "noarch/rust-std-x86_64-unknown-linux-gnu-1.100.1-h480d76f_0.conda":
        "f45db161af8ce8e7867e6a76a05f3da9dcde7e20a30825f7a2ea2b3c5a12e9f0",
    "noarch/rust-std-x86_64-pc-windows-msvc-1.100.1-h5a2a77e_0.conda":
        "3f1eb9efdcc4b2a7382273fe8eb2d3c5edc568a2221e2bd1126cefbc26576bbc",
}

shutil.rmtree(staging, ignore_errors=True)
for path, digest in packages.items():
    data = urllib.request.urlopen(base + path).read()
    if hashlib.sha256(data).hexdigest() != digest:
        sys.exit(f"sha256 mismatch: {path}")
    archive = zipfile.ZipFile(io.BytesIO(data))
    for name in archive.namelist():
        if name.startswith("pkg-"):
            with zstandard.ZstdDecompressor().stream_reader(archive.open(name)) as reader:
                tarfile.open(fileobj=reader, mode="r|").extractall(staging, filter="tar")

shutil.move(staging / "Library/lib/rustlib" / target, staging / "lib/rustlib" / target)
shutil.rmtree(prefix, ignore_errors=True)
staging.rename(prefix)
PY
}

if ! has_toolchain; then
    [ -x "${prefix}/bin/cargo" ] || install_toolchain
    for name in cargo rustc rustdoc rustfmt cargo-fmt cargo-clippy clippy-driver; do
        ln -sf "${prefix}/bin/${name}" "/usr/local/bin/${name}"
    done
    export PATH="${prefix}/bin:${PATH}"
fi

bash scripts/check-worklog.sh
cargo fmt --all -- --check
cargo clippy --workspace --lib --locked --target "$target" -- -D warnings
cargo clippy --workspace --all-targets --locked --target "$target" -- -D warnings
cargo test -p ivtc-core -p ivtc-cli -p xtask --locked
