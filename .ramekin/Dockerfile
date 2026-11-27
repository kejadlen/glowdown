# Extends the ramekin base image with the dev shell from flake.nix, so the
# container can run `uv run pytest` against the same uv.lock as the host.
#
# The host gets Python and uv from nixpkgs; Debian has Python 3.13 but no uv
# package, so uv comes from the astral-sh release tarball, pinned by version
# and checksum. Keep UV_VERSION in step with the flake's nixpkgs:
#
#   nix develop .. -c uv --version
#
# Every dependency in firmament/uv.lock ships a manylinux_2_28_aarch64 wheel,
# so Debian's Python resolves the same lock without the flake's
# LD_LIBRARY_PATH shim, which only exists because Nix's Python doesn't search
# system library paths.
#
# aarch64 only: the tarball name below names the architecture, so on an x86_64
# host the checksum fails. Swap in the x86_64 tarball and its sha256 there.

FROM ramekin-agent

ARG UV_VERSION=0.13.9
# sha256 of uv-aarch64-unknown-linux-gnu.tar.gz for UV_VERSION, from the
# release's uv-aarch64-unknown-linux-gnu.tar.gz.sha256.
ARG UV_SHA256=0797542018e541a9288855df555c8077eed06f7a47d206362030480e8ecc9f3d

RUN apt-get update && apt-get install -y --no-install-recommends \
        python3.13 \
        python3.13-venv \
    && rm -rf /var/lib/apt/lists/* \
    && curl -fsSL "https://github.com/astral-sh/uv/releases/download/${UV_VERSION}/uv-aarch64-unknown-linux-gnu.tar.gz" -o /tmp/uv.tar.gz \
    && echo "${UV_SHA256}  /tmp/uv.tar.gz" | sha256sum -c - \
    && tar -xzf /tmp/uv.tar.gz -C /usr/local/bin --strip-components=1 \
    && rm /tmp/uv.tar.gz

# Match the flake: use this interpreter, never download another. The project environment
# lives outside the bind mount, so the container's venv never replaces the host's .venv
# (which links a Nix Python this container doesn't have).
ENV UV_PYTHON=/usr/bin/python3.13 \
    UV_PYTHON_DOWNLOADS=never \
    UV_PROJECT_ENVIRONMENT=/tmp/uv-env
