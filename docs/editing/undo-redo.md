# Undo and redo

Use **Edit → Undo** to reverse the last project edit. Use **Edit → Redo** to apply it again.

| Action | macOS | Windows and Linux |
| --- | --- | --- |
| Undo | Command+Z | Ctrl+Z |
| Redo | Command+Shift+Z | Ctrl+Shift+Z |

The Edit menu is in the macOS menu bar. On Windows and Linux, open the application menu in the toolbar. Unavailable actions are disabled.

## Edits in history

History covers committed track, clip, MIDI-note, instrument, effect, modulation, mix, loop-range, and project-settings changes. Imports, sample preparation, and time stretching enter history only after they succeed. Group edits return in one step. A knob or fader drag also returns in one step.

Undo retains the current playback position. Restoring a different sample rate or buffer size stops playback; press Play to resume. Prepared audio stays available while its history step is retained, even if the source file later becomes unavailable.

Selection, zoom, scrolling, playback, and seeking do not add undo steps. Text fields keep their own text undo behavior while you edit them. Project undo is unavailable during an active drag, blocking operation, or dialog.

## History limits and saving

A new edit after Undo clears Redo. A cancelled edit or an edit with no change keeps Redo. The session retains up to 100 undo steps and limits their estimated memory to 128 MiB. Large edits or audio memory pressure can remove older steps sooner. The app removes these older steps without showing a notice. The current project stays intact. Prepared audio shared with the current project does not count toward the history limit.

Save and Save As retain history. Undo keeps the current save folder and does not change source recordings or exported files. Returning to the saved project state clears the unsaved marker unless you also changed the saved playhead position. Opening, closing, or creating a project clears history. History is not saved in the project file.

Copying generated stems during Save As does not add an undo step or clear Redo. Changing the project name during Save As adds an undo step like other name edits.

## MIDI edits during audio preparation

MIDI edits enter history as you make them, including while sample audio is preparing. Undo or Redo can request audio preparation for the restored notes. Preparation completion adds no history step. Cancel or failure keeps the visible edit; use Undo to reverse it. Existing playback can use the previous prepared version until the restored audio is ready.
