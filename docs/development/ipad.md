# Build the native apps in Xcode

Open [SoundDesk.xcodeproj](../../SoundDesk.xcodeproj) at the repository root. Both shared schemes build the Rust audio bridge automatically. Use full Xcode with the platform 26 or newer SDKs, the [macOS build tools](macos.md), and the pinned Rust toolchain. Keep the default Cargo target directory.

- **SoundDesk macOS** — select My Mac and press Run. This target embeds the Rust dynamic library, bundled demo and desktop resources. The minimum OS is macOS 26.
- **SoundDesk iPadOS** — use Apple Silicon and install the Rust targets below. Select an iPad simulator or connected iPad running iPadOS 26 or later.

```sh
rustup target add aarch64-apple-ios-sim aarch64-apple-ios
open SoundDesk.xcodeproj
```

The shared editor lives in `apps/macos`. The iPad target adds UIKit adapters from `apps/ipad` and links a static build of the same Rust crate. The build phase runs `apps/build-xcode.sh`. Both Xcode targets compile the shared `SoundDesk.icon` source for their app icons. Use the existing desktop packaging workflow for distribution.

See [project transfer and editing](../projects/ipad.md) and [workflow validation](workflow-validation.md).

## Local development signing

Create `apps/SoundDeskSigning.local.xcconfig` to use your development team for
My Mac and a connected iPad. Both targets load this optional, Git-ignored file.
Replace `YOUR_TEAM_ID` with your Apple Developer team ID.

```xcconfig
CODE_SIGN_STYLE[sdk=macosx*] = Automatic
CODE_SIGN_IDENTITY[sdk=macosx*] = Apple Development
DEVELOPMENT_TEAM[sdk=macosx*] = YOUR_TEAM_ID

CODE_SIGN_STYLE[sdk=iphoneos*] = Automatic
CODE_SIGN_IDENTITY[sdk=iphoneos*] = Apple Development
DEVELOPMENT_TEAM[sdk=iphoneos*] = YOUR_TEAM_ID
```

Use the local file for signing changes. With the shared settings, My Mac
uses ad hoc signing and the iPad simulator builds without a team.

## Platform differences

The targets share SwiftUI commands for File, Edit, View, Track, Clip, Effects and Transport. The iPad app uses the system menu bar. It presents Settings in a sheet and uses Files for project folders, audio and exports. The top toolbar shows the sidebar button, project status, transport and timing on the left. On the right, New Project, Open Project and App Settings come before a divider. Project Settings and Export Project follow, then a separate glass group for Undo and Redo. The bottom toolbar shows the view and panel controls on the left and Fit Arrangement and zoom on the right. Narrow windows can wrap the top and bottom toolbars independently. Windowed mode reserves the leading edge for the system window controls.

The catalog selector, audio options, inline rename field and vertical mixer sliders use iPad controls. UIKit supplies pinch, touch metadata and long-press drag input. AppKit supplies desktop pointer and window handling. Verify the shared command handlers and each platform's input behavior separately.

## Swift component names

Use `SoundDesk` for app-wide types such as `SoundDeskApp`, `SoundDeskWorkspace`, `SoundDeskProject` and `SoundDeskPlayback`. Name feature views and controls after their function, such as `MixerView`, `InstrumentView` and `EffectKnobSpec`. Reserve `Timeline` for arrangement code such as `TimelineGrid` and `TimelineClipPlacement`. The C bridge and persisted settings retain their existing names.
