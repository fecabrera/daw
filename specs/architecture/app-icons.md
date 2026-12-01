# Desktop application icons

The app uses the approved V4 split waveform with eight capsule bars and
offset left and right halves. The default palette pairs a lime (`#DCFA72`)
tile with a graphite waveform. Assets belong to `crates/ui/assets/app-icon`.
The original raster concepts were generated with the built-in image tool.
The macOS product now uses an editable native Icon Composer document with a
vector waveform and a native graphite background, as requested. No third-party
logo or icon pack is used.

## Platform variants

| Platform | Appearance | Integration |
| --- | --- | --- |
| macOS bundle | Native lime background and graphite glass waveform in Default appearance | `SoundDesk.icon` compiled to `Assets.car` and `SoundDesk.icns`; plist declares `CFBundleIconName=SoundDesk` and the fallback icon file |
| Direct macOS Cargo launch | Icon Composer's static Golden Gate Default rendition | Embedded `macos.png` supplied to eframe because no bundle catalog exists |
| Windows | Flat graphite waveform on rounded lime tile | Multi-resolution `SoundDesk.ico` embedded with Windows SDK `rc.exe`; `windows.png` supplied to eframe |
| Linux | Same flat graphite waveform and rounded lime tile | Scalable SVG and eight PNG sizes embedded in a GTK GResource, plus packaged hicolor icons and matching desktop entry |

The CLI and effect plugins do not use the application icon. Icon lookup and
image decoding run during startup, outside audio processing.

## Native macOS ownership and size

`SoundDesk.icon/icon.json` defines the graphite fill, waveform group, native shadow and
translucency. `SoundDesk.icon/Assets/Waveform.svg` defines the eight capsule shapes.
The layers contain no baked corner mask, outer padding, rim or glass lighting.
Apple's compiler and renderer supply those effects and the platform geometry.
This follows [Apple's Icon Composer workflow](https://developer.apple.com/documentation/xcode/creating-your-app-icon-using-icon-composer)
and [app-icon guidance](https://developer.apple.com/design/human-interface-guidelines/app-icons).

When the main bundle declares `CFBundleIconName`, the desktop passes an explicitly
empty icon to eframe. eframe treats this value as a request to leave the native
application icon alone. This preserves the layered catalog and system appearance.
Leaving the viewport icon unset would allow eframe's default icon; assigning a
PNG would replace the layered icon with a static image. Direct Cargo launches
have no catalog, so they receive the Apple-rendered static fallback instead.

Icon Composer's `ictool` exports the fallback tile at 412×412 with the macOS
platform, Default appearance and design generation 27 (Golden Gate). The
shared iOS and macOS design in `SoundDesk.icon` fills the export canvas in this
rendition. The script centers the tile on a 512×512 canvas with 50 transparent
pixels on each side to match the previous Dock footprint. Xcode's `actool`
compiles the bundle catalog and compatibility ICNS from the same document.

## Source artwork and exports

All platforms share `SoundDesk.icon/Assets/Waveform.svg` as their waveform source.
macOS additionally uses the gradient, glass properties and layer transforms in
`SoundDesk.icon/icon.json`. Windows and Linux compose the shared waveform over
`desktop-background.svg`, which supplies the portable tile geometry. The
exporter reads the Default tile and waveform colors from `icon.json` and
renders them as flat fills. If the waveform has no Default fill specialization,
the exporter uses its SVG fill. Linux installs this self-contained composite
as its scalable icon; PNG fallbacks and the Windows ICO use the same composition.
Keep source documents and exports in version control; remove obsolete raster
masters and duplicate exports.

```sh
python3 tools/export_app_icons.py --platform macos
python3 tools/export_app_icons.py --platform windows
python3 tools/export_app_icons.py --platform linux
```

Omitting `--platform` exports all platforms; `--platform desktop` exports only
Windows and Linux. macOS export requires full Xcode with Icon
Composer and uses `actool`, `ictool` and `sips`. Tool lookup respects `DEVELOPER_DIR`, then
checks the selected developer directory and the standard Xcode installation.
Windows/Linux raster export requires `rsvg-convert` from librsvg. Linux also
requires `glib-compile-resources` from GLib for its embedded resource. Ordinary builds
use committed exports and need no Composer, graphics session or image service.
Regenerate macOS assets on a native machine with graphics-service access.

The macOS packager copies `Assets.car` and `SoundDesk.icns` into Resources. The Linux
ZIP includes its desktop entry and hicolor files under `share`. Windows resource
compilation failure stops the build; Linux resource-registration failure logs a
warning and retains the platform fallback. Embedded viewport PNGs must decode
successfully at startup.

## Verification

Packaging fixtures check the macOS plist keys and catalog/icon bytes, every
Linux icon size, the launcher icon name and transactional package publication.
Inspect native Composer rendering, catalog contents and the standalone PNG.
Check the running bundle after the first frame so a runtime override cannot go
unnoticed. Finder/Dock, Windows Explorer/taskbar and Linux shell appearance
checks remain distinct from file, compilation and packaging checks.
