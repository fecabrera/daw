# Edit a SoundDesk project on iPad

1. On desktop, save a copy and collect its sources. Copy the whole folder, including project.json and the media, to Files. Render tracks that depend on desktop plug-ins to audio first.
2. In SoundDesk, reveal the iPad menu bar and tap **File → Open** and select the folder. Tap **Save project** in the top toolbar to save to that folder. Use **Save as** to work in a new folder.
3. Use the top bar to play, stop, loop and switch between Timeline, Instrument and Mixer. In wide windows, the project buttons are New, Open, and Save. The ellipsis after Save opens Export, App Settings, and the remaining File commands. In narrow windows, the project buttons collapse into an ellipsis that opens the full **File** menu. Hide the catalog for more space. Select a MIDI track or beat subtrack to edit its instrument.
4. Drag to edit and pinch the timeline to zoom. Use Undo and Redo in the Edit menu to step through changes.
5. Tap **File → Export**, choose the format and range, then tap **Save to Files** when rendering finishes. Select the destination and confirm.

This development target shares the native desktop editor and live Rust audio engine. Desktop VST3 and CLAP binaries and desktop stem separation are unavailable. Keep the collected folder accessible while editing. Device audio, recording and file providers still need physical iPad testing.
