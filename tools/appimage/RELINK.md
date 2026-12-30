# Rebuild the SoundDesk AppImage launcher with modified libfuse

Use an x86-64 or ARM64 Linux system with administrator access and an internet connection.
The upstream build script downloads Alpine Linux 3.21.0, uses `sudo` to set up
an isolated filesystem on the host (a chroot), and installs build tools there.
Install Bash, `wget`, `curl`, GnuPG 2 (available as `gpg2`), and `patch` on
the host. You also need the usual Linux tools, including `tar`, `sha256sum`,
`mount`, and `chroot`.

## Prepare the sources

Start in the directory containing the original `SoundDesk-linux-x64.AppImage`.
On ARM64, replace `linux-x64` with `linux-arm64` and `x86_64` with `aarch64` throughout.
Use the same shell for the commands below.

```sh
original="$PWD/SoundDesk-linux-x64.AppImage"
chmod u+x "$original"
work_dir=$(mktemp -d)
cd "$work_dir"
"$original" --appimage-extract
materials="$work_dir/squashfs-root/licenses/appimage-runtime"
tar -xzf "$materials/type2-runtime-20251108.tar.gz"
cd type2-runtime-20251108
mkdir -p src/relink-inputs
tar -xJf "$materials/fuse-3.15.0.tar.xz" -C src/relink-inputs
cp "$materials/squashfuse-0.5.2.tar.gz" src/relink-inputs/
patch -d src/relink-inputs/fuse-3.15.0 -p1 < patches/libfuse/mount.c.diff
```

Modify libfuse in `src/relink-inputs/fuse-3.15.0`. The upstream chroot script
copies `src` into `/src` inside Alpine.

## Build the launcher

In `scripts/common/install-dependencies.sh`, replace the libfuse download,
checksum, extraction, `pushd`, and patch lines (from the first `wget` through
the `patch -p1` line) with these two lines. The Meson and Ninja commands that
follow build and install your modified libfuse as a static library.

```sh
cp -R /src/relink-inputs/fuse-3.15.0 .
pushd fuse-3.15.0
```

In the same script, replace the squashfuse `wget` line with the following
line. Keep the SHA-256 check and subsequent squashfuse build commands.

```sh
cp /src/relink-inputs/squashfuse-0.5.2.tar.gz 0.5.2.tar.gz
```

Run the build from the extracted `type2-runtime-20251108` directory. The
upstream script builds and links the launcher, adds the AppImage header, and
writes `out/runtime-x86_64`.

```sh
ALPINE_ARCH=x86_64 scripts/chroot/chroot_build.sh
test -s out/runtime-x86_64
```

The Alpine package repository supplies the compiler and other libraries. Its
package revisions can change. These steps aim to produce a working launcher
with your modified libfuse. The full procedure still needs a Linux test.

## Package and test the modified AppImage

Use the extracted SoundDesk files and the rebuilt launcher. Download
appimagetool 1.9.1 and check its SHA-256 before running it.

```sh
tool="$work_dir/appimagetool-x86_64.AppImage"
curl -fL https://github.com/AppImage/appimagetool/releases/download/1.9.1/appimagetool-x86_64.AppImage -o "$tool"
# On ARM64 use the SHA-256 digest for appimagetool-aarch64.AppImage
# from the GitHub release instead of the x86-64 digest below.
printf '%s  %s\n' ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0 "$tool" | sha256sum -c -
```

Continue after the checksum reports `OK`.

```sh
chmod u+x "$tool"
APPIMAGE_EXTRACT_AND_RUN=1 ARCH=x86_64 VERSION="$(cat "$work_dir/squashfs-root/VERSION.txt")" \
  "$tool" --no-appstream --runtime-file "$PWD/out/runtime-x86_64" \
  "$work_dir/squashfs-root" "$work_dir/SoundDesk-modified.AppImage"
```

On a matching Linux desktop with access to `/dev/fuse`, run the new AppImage
through FUSE and check the behavior changed by your libfuse edit. The
`--appimage-extract-and-run` option bypasses FUSE.

```sh
env -u APPIMAGE_EXTRACT_AND_RUN "$work_dir/SoundDesk-modified.AppImage"
```
