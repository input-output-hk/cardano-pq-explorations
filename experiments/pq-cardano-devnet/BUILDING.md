# Build prerequisites

The devnet can be built on Linux without this repository's development
container. The commands below target Debian/Ubuntu. Other distributions
need equivalent packages. Use GHC 9.6.7 and cabal-install 3.14.1.0, matching
the tested build.

## System packages

```shell
sudo apt-get update
sudo apt-get install -y \
  build-essential autoconf automake libtool autotools-dev pkg-config \
  libgmp-dev zlib1g-dev libffi-dev libnuma-dev libncurses-dev \
  libsnappy-dev unzip \
  git curl ca-certificates jq python3 iproute2
```

`libsnappy-dev` supplies the native Snappy library and headers.
Install protoc 36.2, matching the recorded build, on Linux x86-64 or
ARM64. Distribution packages may provide older versions:

```shell
PROTOC_BUILD_DIR="$(mktemp -d)"
case "$(uname -m)" in
  x86_64) PROTOC_ARCH=x86_64 ;;
  aarch64|arm64) PROTOC_ARCH=aarch_64 ;;
  *) echo "Install protoc 36.2 for this architecture before continuing"; exit 1 ;;
esac
curl -fL "https://github.com/protocolbuffers/protobuf/releases/download/v36.2/protoc-36.2-linux-${PROTOC_ARCH}.zip" \
  -o "$PROTOC_BUILD_DIR/protoc.zip"
unzip -q "$PROTOC_BUILD_DIR/protoc.zip" -d "$PROTOC_BUILD_DIR/unpacked"
sudo install -m 755 "$PROTOC_BUILD_DIR/unpacked/bin/protoc" /usr/local/bin/protoc
sudo mkdir -p /usr/local/include
sudo cp -R "$PROTOC_BUILD_DIR/unpacked/include/." /usr/local/include/
protoc --version
```

The supplied common Cabal settings select serial block I/O and disable
systemd journal support. They avoid requiring liburing or libsystemd and
match the tested configuration. The harness collects JSON logs from node
stdout, so it does not need a running systemd service.

## Cardano native libraries

Cardano also requires IOG's libsodium fork, secp256k1 and blst. Distribution
libsodium is not a substitute: the fork provides the VRF functions used by
Cardano. The following installs the same source versions selected by the
[container Dockerfile](../../.devcontainer/Dockerfile), under `/usr/local`.
Run once on a build machine that does not already provide these libraries.
Use an empty build directory of your choice:

```shell
NATIVE_BUILD_DIR="$(mktemp -d)"
cd "$NATIVE_BUILD_DIR"

git clone --branch iquerejeta/vrf_batchverify --single-branch \
  https://github.com/input-output-hk/libsodium.git
(
  cd libsodium
  autoreconf -fi
  mkdir -p build-aux
  cp /usr/share/misc/config.guess /usr/share/misc/config.sub build-aux/
  ./configure --prefix=/usr/local
  make -j"$(nproc)"
  sudo make install
)

git clone --branch v0.3.2 --single-branch \
  https://github.com/bitcoin-core/secp256k1.git
(
  cd secp256k1
  ./autogen.sh
  ./configure --prefix=/usr/local --enable-module-schnorrsig \
    --enable-module-recovery --enable-module-ecdh
  make -j"$(nproc)"
  sudo make install
)

git clone --branch v0.3.17 --single-branch \
  https://github.com/supranational/blst.git
(
  cd blst
  ./build.sh
  sudo install -d /usr/local/lib/pkgconfig /usr/local/include
  sudo install -m 644 libblst.a /usr/local/lib/
  sudo install -m 644 bindings/blst*.h /usr/local/include/
)
cat > libblst.pc <<'PC'
prefix=/usr/local
libdir=${prefix}/lib
includedir=${prefix}/include

Name: libblst
Description: BLS12-381 signature library
Version: 0.3.17
Libs: -L${libdir} -lblst
Cflags: -I${includedir}
PC
sudo install -m 644 libblst.pc /usr/local/lib/pkgconfig/
sudo ldconfig
export PKG_CONFIG_PATH="/usr/local/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
```

Check the tools and library discovery:

```shell
ghc --numeric-version
cabal --numeric-version
protoc --version
pkg-config --modversion libsodium libsecp256k1 libblst
```

Return to the repository root and follow [Reproduce the experiments](README.md).
No files from a previous run, private build directory, or prebuilt node
binary are required. Cabal fetches the source revisions pinned by the node
project; internet access to GitHub, Hackage and the Cardano Haskell Packages
index is required on a fresh machine.

## Development container

The [Dockerfile](../../.devcontainer/Dockerfile) installs the native
libraries and Haskell tools. Rebuild the image after changing its package
list; editing the Dockerfile does not install packages into a running
container. Keep machine-specific library overrides out of the variant
files. With Snappy installed as a system package, no Snappy-specific
`extra-lib-dirs`, `extra-include-dirs` or `LD_LIBRARY_PATH` is needed.
