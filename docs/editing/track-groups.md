# Track groups

A track group is a stereo processing bus. Its children send their output to the group instead of directly to Master. Groups can contain audio tracks, MIDI tracks, beat tracks, and other groups.

## Create and arrange a group

### Create an empty group or group existing tracks

Choose **Add group** from the Track menubar, the Tracks Plus menu or its blank-space context menu to create an empty group. Existing tracks keep their positions and group membership. The new group becomes selected. Right-click a group to add an audio, MIDI or beat track or a nested empty group inside it. The Tracks panel expands the parent to show its new child.

To group existing tracks:

1. Select track headers. Shift-click or Command/Ctrl-click toggles selection.
2. Choose **Track > Group**, press Command+G on macOS or Ctrl+G on Windows/Linux, or use the track context menu.
3. Use the borderless arrow beside the group name to hide or show its children in Timeline, Instrument, and Mixer. Hidden tracks continue to play.

In Timeline, child track panels sit inside their group with a left margin that increases for the first three nesting levels. The group panel encloses all visible children. Selection uses background highlights without an outline. Their right edges line up, and the last child shares the group's bottom border. Nested groups use the same layout.

A track-color strip marks each header. For expanded groups, that color continues
along the nesting gutter beside the children. Nested headers retain their own
track colors. Beat subtrack headers inherit their beat parent's color.
Icons, disclosure arrows and controls sit to the right of the color strip.

The new group starts at 0 dB, with pan centered and Mute and Solo off. It starts without effects. Children keep their clips, instruments, effects, levels, and identities. Grouping tracks that are apart brings them together in their existing order.

### Move tracks and nested groups

In Timeline or in Instrument’s **Tracks** panel, drag an audio, MIDI or beat track's icon, name, or blank header area into the middle of a group row to add it to that group. This also works when the group is collapsed. Drag a group to move its complete subtree. Drop near a row edge to reorder. Use the left side of the track header when dropping at an edge to move to an outer group, or drop after the last row to return to Master. The insertion line shows the destination. Release to apply; Escape, focus loss, or dropping outside the track area cancels. A group cannot be moved into itself or one of its children.

A beat parent joins a project track group as one track. Its [subtracks](../views/beat-editor.md#instrument-layers-and-output) remain inside that
beat instrument; they are separate from project track groups.

Dragging a selected project track moves all selected tracks in project order. Selected groups include their complete subtrees; selected descendants move once. Drop in the middle of an existing group row to add the selection to that group, including collapsed groups. Edge drops reorder the selection. The move commits as one undoable transaction on release.

## Mix and process

### Controls and signal flow

Select the group to use the existing gain, pan, Mute, Solo, meters, and effects lane. Add, reorder, copy, collapse, bypass, and remove group effects as with track effects. Group pan balances the stereo sum.

The signal follows this order:

```text
Child source → child effects → child gain/pan
    → group sum → group effects → group gain/pan
    → parent group, or Master effects → Master gain
```

Group effects process the combined child sound. For example, one group compressor reacts to the combined level. Meters show each track or group's output after its own gain and pan. Muting a group silences its output; its child processing and meters continue.

### Solo and playback alignment

Solo selects siblings at each level. A soloed child opens the path through its parent groups and excludes other branches. Soloing a beat subtrack opens the same path through its beat parent. Soloing a group includes its children, subject to their own Mute and Solo controls. Solo takes precedence over Mute on the same track or group.

Effects with latency remain aligned across children, nested groups, other tracks, and Master. Playback and export use the same routing. Changing group membership during playback can require background preparation before the change becomes audible.

### Source limits and sends

A group cannot contain clips or an instrument. Add sources to its child tracks. Dragging clips onto a group bus shows an invalid-action cursor. Releasing there cancels the entire move or copy without an error dialog. Audio file drags also show the invalid-action cursor over the group row or its header. Dropping there does not import the file or show an error dialog. Continue dragging to a child track for clips, or a child audio track for audio files.

Group effects cannot use a child's instrument modulators as shared sources; those assignments remain scoped to their original track.

Group Mute silences the normal group output while group and child sends keep running. Muting a child removes it from the group sum but retains that child’s own sends. See [track sends and Returns](track-sends.md).

## Ungroup, duplicate, and delete

Select one group and choose **Ungroup**, or press Command+Shift+G on macOS or Ctrl+Shift+G on Windows/Linux, to remove its bus and keep its children. The children move to the group's parent. The removed group's gain, pan, Mute, Solo, and effects stop affecting the sound.

Duplicate copies the group structure, instruments, and settings into new tracks. As with ordinary track duplication, the copied tracks start without clips. Delete removes the group and its complete subtree. Selecting both a group and a child does not duplicate or delete the child twice.

These edits support [undo and redo](undo-redo.md). Group membership, settings, effects, and collapsed state are saved with the project.

## Track menus

The Track menu separates its actions into six groups:

- Add audio track, Add MIDI track, Add beat track.
- Add group, Add Return, Add subtrack.
- Rename, Duplicate, Bounce.
- Group, Ungroup.
- Mute, Solo.
- Delete.

In Timeline and Mixer, right-click a track to open its context menu. It groups
Rename, Duplicate, and Bounce first, then Group and Ungroup, then Delete.
These commands use the existing track selection and shortcuts. Beat-track
menus also offer **Add subtrack** for the beat you right-clicked.
