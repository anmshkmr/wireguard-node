# Multi-stage multi-arch build for the wireguard-node data-plane binary.
#
# Single arch:
#   nerdctl build -f docker/Dockerfile --platform linux/amd64 -t wireguard-node .
#
# Multi-arch (no emulation needed):
#   nerdctl build -f docker/Dockerfile \
#     --platform linux/amd64,linux/arm64 \
#     -t <registry>/wireguard-node:tag .
#   nerdctl push --all-platforms <registry>/wireguard-node:tag

FROM --platform=$BUILDPLATFORM rust:1.100-bookworm AS builder

ARG TARGETARCH

WORKDIR /build
# Cargo.lock pins every dependency version, so a rebuild of the same commit
# produces the same binary; --locked below fails the build if it's out of date.
COPY Cargo.toml Cargo.lock ./
COPY src/ src/

# Map TARGETARCH to Rust target triple and install cross-linker.
RUN case "$TARGETARCH" in \
      amd64) RUST_TARGET=x86_64-unknown-linux-gnu;  CROSS_PKG=gcc-x86-64-linux-gnu; DEB_ARCH=amd64  ;; \
      arm64) RUST_TARGET=aarch64-unknown-linux-gnu;  CROSS_PKG=gcc-aarch64-linux-gnu; DEB_ARCH=arm64 ;; \
      *)     echo "unsupported arch: $TARGETARCH" && exit 1 ;; \
    esac && \
    echo "$RUST_TARGET" > /tmp/rust_target && \
    echo "$DEB_ARCH" > /tmp/deb_arch && \
    rustup target add "$RUST_TARGET" && \
    apt-get update && apt-get install -y "$CROSS_PKG" ca-certificates && \
    rm -rf /var/lib/apt/lists/*

ENV CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER=x86_64-linux-gnu-gcc
ENV CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc

RUN RUST_TARGET=$(cat /tmp/rust_target) && \
    cargo build --release --locked --bin wireguard-node \
      --target "$RUST_TARGET" && \
    cp target/$RUST_TARGET/release/wireguard-node /build/wireguard-node

# Download target-arch runtime packages without executing them (no emulation).
# These are extracted into /runtime-root and COPYed into the final image.
# When TARGETARCH matches the builder's native arch, omit the :arch qualifier
# since apt treats the native architecture as implicit.
RUN DEB_ARCH=$(cat /tmp/deb_arch) && \
    NATIVE_ARCH=$(dpkg --print-architecture) && \
    if [ "$DEB_ARCH" != "$NATIVE_ARCH" ]; then \
      dpkg --add-architecture "$DEB_ARCH"; \
      SUFFIX=":${DEB_ARCH}"; \
    else \
      SUFFIX=""; \
    fi && \
    apt-get update && \
    mkdir -p /deb-download /runtime-root && \
    cd /deb-download && \
    apt-get download \
      wireguard-tools${SUFFIX} \
      iptables${SUFFIX} \
      iproute2${SUFFIX} \
      procps${SUFFIX} \
      libip4tc2${SUFFIX} \
      libip6tc2${SUFFIX} \
      libxtables12${SUFFIX} \
      libbpf1${SUFFIX} \
      libelf1${SUFFIX} \
      libmnl0${SUFFIX} \
      libcap2-bin${SUFFIX} \
      libcap2${SUFFIX} \
      libproc2-0${SUFFIX} \
      libbsd0${SUFFIX} \
      libmd0${SUFFIX} \
      libnftnl11${SUFFIX} \
      libjansson4${SUFFIX} \
      libnetfilter-conntrack3${SUFFIX} \
      libnfnetlink0${SUFFIX} \
      libdb5.3${SUFFIX} \
      libtirpc3${SUFFIX} \
      libtirpc-common \
      libgssapi-krb5-2${SUFFIX} \
      libkrb5-3${SUFFIX} \
      libk5crypto3${SUFFIX} \
      libkrb5support0${SUFFIX} \
      libcom-err2${SUFFIX} \
      libkeyutils1${SUFFIX} \
      libssl3${SUFFIX} \
      libncursesw6${SUFFIX} \
      libtinfo6${SUFFIX} && \
    for f in *.deb; do dpkg-deb -x "$f" /runtime-root/; done && \
    rm -rf /deb-download && \
    # Flatten merged-usr symlink dirs (/bin, /sbin, /lib) into /usr/* so COPY
    # doesn't conflict with bookworm-slim's symlinks.
    for d in bin sbin lib; do \
      if [ -d "/runtime-root/$d" ] && [ ! -L "/runtime-root/$d" ]; then \
        cp -a /runtime-root/$d/* /runtime-root/usr/$d/ 2>/dev/null || true; \
        rm -rf /runtime-root/$d; \
      fi; \
    done && \
    # iptables deb ships xtables-nft-multi; create the symlinks that the
    # alternatives system would normally manage.
    ln -sf xtables-nft-multi /runtime-root/usr/sbin/iptables && \
    ln -sf xtables-nft-multi /runtime-root/usr/sbin/iptables-save && \
    ln -sf xtables-nft-multi /runtime-root/usr/sbin/iptables-restore && \
    ln -sf xtables-nft-multi /runtime-root/usr/sbin/ip6tables && \
    ln -sf xtables-nft-multi /runtime-root/usr/sbin/ip6tables-save && \
    ln -sf xtables-nft-multi /runtime-root/usr/sbin/ip6tables-restore

# --- Runtime: no RUN commands, no emulation needed ---
FROM debian:bookworm-slim

COPY --from=builder /runtime-root/usr/ /usr/
COPY --from=builder /etc/ssl/certs/ca-certificates.crt /etc/ssl/certs/ca-certificates.crt
COPY --from=builder /build/wireguard-node /usr/local/bin/wireguard-node

ENTRYPOINT ["wireguard-node"]
