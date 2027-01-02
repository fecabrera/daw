# Beat pattern editor design and decisions

Implementation requirements and design records. For user instructions, see the [user guide](../../docs/views/beat-editor.md).

Status: Beat MVP implemented across the project model, storage, renderer, CLI and the desktop workspace; native platform acceptance remains open. Last updated: 2026-11-21.

The beat editor opens below the arrangement in Timeline. Double-click a beat clip in the arrangement to open it and fit the step grid. It shows one step row per beat subtrack. Instrument opens the selected subtrack’s Layers page with source layers, local LFO, Envelope and Output. Selecting the beat parent shows the standard empty Layers pane and the parent Effects Lane. The shared Tracks panel lists subtracks as children of their parent. Both views share subtrack creation, single/group selection, deletion, rename, reorder, gain and pan. Mixer controls both the parent beat track and its expandable subtrack strips.

The [staged implementation plan](beat-tracks-plan.md) defines delivery gates, shared-code boundaries and remaining data/UI decisions. It supersedes the older Units-view placement and D33's historical exclusion of beat processing from Instrument. Current views are Timeline, Instrument, and Mixer. A beat subtrack is the child previously called a beat lane; it is not a project track group or a MIDI instrument layer.

The 2026-11-16 Mixer request supersedes the earlier parent-only restriction;
see [beat subtrack strips](mixer.md#beat-subtrack-strips).

The [audio sidechain modulation contract](../modulation/audio-sidechain-plan.md#source-picker-and-connection-controls)
extends the Beat MVP. A modulation connection can select All or an individual
Beat subtrack. The shared audio graph checks the resulting route for feedback.

## Confirmed requirements

| ID | Requirement | Consequence |
| --- | --- | --- |
| B01 | Support audio, MIDI, and beat track types. | Keep track type separate from the active clip editor. |
| B02 | Add a beat pattern editor in the Timeline editor pane with lanes and step toggles. | Users can enable or disable steps to build beats. |
| B03 | Every beat subtrack is an instrument. | Source choice belongs to its layers; do not classify subtracks as audio or MIDI. |
| B04 | Each lane has its own sources and effects, including samples or synths as appropriate. | Lane processing must be independent and use the shared modular-unit core. |
| B05 | Mixer controls the beat parent and its subtracks. | Reuse group-style disclosure and shared Mixer strips; retain independent subtrack identities and the existing audio path. |
| B06 | The Instrument view controls sources, effects, and modulators for beat subtracks. | Keep subtrack processing inside its Instrument group. |
| B07 | The beat pattern editor handles beat creation only. | Keep step and pattern editing in the Timeline editor pane and processing configuration in Instrument. |
| B08 | Each beat subtrack is one independently configured instrument with its own source layers. | Retain future subtrack polyphony without introducing audio/MIDI subtrack types. |
| B09 | Use Timeline, Instrument, and Mixer as the view names. | The Timeline editor pane follows the clip type. Instrument handles processing and Mixer handles tracks. |
| B10 | Treat beat and MIDI patterns as clip audio sources, like audio files. | Clip trimming and looping change the clip without changing its underlying source. |
| B11 | Editing a beat or MIDI pattern creates a new source. | Other clips retain their existing source and content. |
| B12 | A parent beat track has its own effects, in addition to each lane's effects. | Reuse subtrack effects inside Instrument and the existing parent-track effects lane. |
| B13 | Beat lanes have independent controls. | Expose subtrack processing in Instrument and shared mix controls in the Timeline editor pane, Instrument, and Mixer; the parent Mixer strip controls the whole beat. |
| B14 | The user sets pattern length and step resolution. | Store these settings with the pattern source. |
| B15 | All lanes in a pattern share its length and resolution. | Lane-specific lengths and resolutions are not supported. |
| B16 | Eventually allow customized trigger duration, including one step, until the next trigger, or stopping based on another lane. | Keep trigger duration separate from pattern length and grid resolution. |
| B17 | Let users connect lanes so triggering one stops another. | Use lane trigger events to stop the connected lane; an open/closed hi-hat pair is the reference example. |
| B18 | The Beat MVP allows at most one active voice per subtrack instrument. | Different subtracks can sound together; general MIDI-track polyphony remains governed by D29. |
| B19 | The Beat MVP provides on/off steps, per-step velocity, and one trigger-pitch setting per subtrack. | Defer per-step pitch, swing, probability, and repeated hits. |
| B20 | Each enabled step triggers its subtrack instrument, with note-off after one step. New triggers replace the active voice. | Source trigger modes, envelopes and Amplitude determine audible duration; One-shot sample sources can continue after note-off. Reuse normal instrument lifecycle and short stop fades. |
| B21 | The Beat MVP includes simple lane-stop connections. If connected lanes trigger together, the stopping lane wins. | Stop or suppress the target lane's hit and play the stopping lane's hit. |
| B22 | Double-click a beat clip to open the Timeline editor pane. Fit Clip focuses its step grid. Retain its clip/subtrack selection when switching to Instrument. Keep the same instrument identity when its layer sources change. | No audio/MIDI subtrack creation or conversion command. |
| B23 | The Timeline editor pane and Instrument share subtrack gain, pan, mute and solo; Instrument provides serial subtrack effects. Sum lanes through serial track-level effects. | Defer parallel audio paths, shared-effect sends, and audio sidechains. |
| B24 | Default to one bar and four steps per beat. Retain 1–16 source bars and unstretched steps of 1/4, 1/8, 1/16 or 1/32 bar. | Apply one grid to all lanes; captions measure source bar fractions independently of clip stretch. Saved source enum values remain compatible. |
| B25 | Place the beat pattern editor inside the Timeline editor pane, alongside the audio and MIDI editors. | Choose the editor by clip type and preserve the accepted beat-editing and processing rules. |
| B26 | Give each beat track one beat instrument containing all its lanes. | Each subtrack instrument retains its own source layers, controls, effects, and voice state. Combine lanes into one output bus before parent-track effects and gain/pan. |
| B27 | Add beat track appears in the menubar/application Track menu, Tracks Plus dropdown and creation context menus. | Share one command, label and guard path with the existing Add actions. |
| B28 | The beat editor pane shows one step row per subtrack. Instrument opens the selected subtrack’s standard Layers page. | Retain one parent beat track and one beat instrument. |
| B29 | The Timeline editor pane and Instrument add, select one/several, delete, rename and reorder subtracks. | Share stable IDs, selection, transactions and release-only reorder behavior. |
| B30 | The Timeline editor pane and Instrument expose the same subtrack gain and pan. | Bind shared controls to one canonical bus stage. |
| B31 | Each subtrack instrument owns independent LFO and Envelope lanes. | Restrict additions to the matching child lane and isolate provider ownership/routes between subtracks. |
| B32 | A subtrack has mix controls in the full Tracks panel and its own instrument workspace. | Reuse the shared track headers and normal instrument body. |
| B33 | Beat subtracks are instruments, not audio tracks or separate audio/MIDI lane types. | Add one instrument subtrack directly. Choose Sampler/Oscillator/other supported sources inside its layers; preserve the same subtrack identity when sources change. |
| B34 | Reject beat clip moves, copies and paste between different beat tracks for now. | Preserve stable subtrack bindings; do not match rows by name or position or silently copy instruments. Same-track operations remain allowed. |
| B35 | Retain steps hidden by a shorter or coarser grid. | Hidden steps are silent and return at their original tick and velocity when the grid includes them again. |
| B36 | Beat and MIDI Instrument pages use the same layout shell. | Share header/Plus geometry, the left control-column fill and divider, lane toolbars and a shared Layers scroll area. A selected subtrack uses the MIDI Layers header and Plus. The beat parent uses the audio and group placeholder. |

Audio tracks accept effects only. MIDI tracks accept sources and effects. These shared rules and the unit architecture are defined in [Modular audio units design and decisions](../architecture/modular-audio-units.md). Beat tracks support effects on each lane and on the parent track.

### View responsibilities

Beat patterns open in the Timeline editor pane. Choosing Sampler or Oscillator inside a subtrack does not change which clip editor opens.

| View | Responsibility for beat tracks |
| --- | --- |
| Timeline | Edit the active clip's steps; manage and mix the shared beat subtracks. |
| Instrument | Configure each subtrack group, including independent sources, effects, LFO/Envelope sublanes and shared mix controls. Parent-track effects use their existing lane. |
| Mixer | Control the beat track as a whole or its individual subtracks through expandable child strips. |

BQ05's Mixer and beat-editing responsibilities were resolved on 2026-10-11 through B05–B07. BQ07's parent-track effects and independent lane controls were confirmed through B12–B13; B23 fixes the MVP control set and serial routing.

### Instruments and voices

A beat track owns one beat instrument containing subtrack instruments. Each subtrack owns source layers, its own LFO/Envelope lanes and an Output child lane. Different layers can use Sampler, Oscillator or other supported instrument sources. A sample-based kick and a synthesized snare are both instruments, not different subtrack types. A voice is the processing state for one active note or triggered hit. Initially each beat lane has at most one active instrument voice. Several beat lanes can sound together because the limit applies separately to each lane.

An instrument can contain multiple reusable source units, effects, and modulators. These units form one lane instrument. B18's initial scope was confirmed on 2026-10-11; D29 later enabled polyphony for general MIDI tracks. The Beat MVP retains one voice per lane and replaces the active voice on a new trigger, as specified in B20. Polyphonic beat subtracks remain deferred. B26 follows the shared [source-container architecture](../architecture/modular-audio-units.md#one-source-container-per-track); one parent container does not impose one shared voice across all lanes.

## Accepted Beat MVP scope

Accepted on 2026-10-11 through B19–B24, with current navigation defined by B25.

| Area | Initial behavior | Deferred work |
| --- | --- | --- |
| Pattern grid | 1–16 source bars; unstretched steps of 1/4, 1/8, 1/16 or 1/32 bar. Default one bar at 1/16 bar. All lanes share the source grid. Display ignores clip stretch. | Wider source grids. |
| Step controls | On/off and per-step velocity; one trigger-pitch setting per subtrack. | Per-step pitch, swing, probability, repeated hits. |
| Playback | Steps trigger instruments and send note-off after one step. Source trigger modes, envelopes and Amplitude determine audible duration. New triggers replace the current voice. | Customizable trigger-duration modes and subtrack polyphony. |
| Lane stops | Simple directional stop connections, with a short fade. The stopping lane wins when connected lanes trigger together. | More advanced trigger-control rules. |
| Navigation | Double-click a beat clip or choose Edit clip to open the Timeline editor pane. Use Fit Clip to fit the visible step grid. Retain the clip and subtrack context in Instrument. Add an instrument subtrack, then configure its source layers. | Additional step-editor tools. |
| Controls and audio routing | Share subtrack gain, pan, mute, and solo across views. Apply each subtrack instrument Output gain and pan before its separate effects chain. Sum the subtracks into Beat Output, then apply the parent track effects and gain/pan. Mixer exposes whole-track and subtrack controls. | Parallel audio paths, shared-effect sends, audio sidechains. |

Preserve the source rules in B10–B11 throughout. Editing the pattern or its grid creates a new source; clip trims and loops preserve the source.

## Lane and step interaction

A lane is one row of step toggles. A step is a time slot that the user can enable or disable. The editor will show one row per lane, with toggles across the row. The user chooses one pattern length and step resolution shared by all lanes.

Place a joined two-button mode group before Fit Clip and zoom. Label the
buttons **On/Off** and **Velocity**. Use the same button height as Fit Clip
and the shared toolbar divider after the group. On/Off is the default. Mode
is editor state and creates no project edit. Use the theme border color and
primary text for the selected button, with standard disabled treatment when
there is no clip.

### On/Off

A primary press inside a visible step starts a stroke on the selected clip and
previews the starting step's toggle in the press frame.
Use the normal hover fill for a held step that has toggled off. Fill enabled
steps with the full current accent color.
Trace the pointer between samples across visible tile interiors, including tiles
on other subtracks. Toggle each crossed tile once per stroke. Grid gaps, the
ruler and the audition gutter do not start strokes. Enabled tiles become empty.
Empty tiles gain a hit at velocity 100. Hidden hits remain stored.

### Velocity

Map pointer height in each crossed tile linearly from 127 at the top to 1 at
the bottom. Paint skipped tiles along the pointer segment at the height
where the segment leaves the tile. Revisit a tile to update its preview.
Empty tiles crossed during the stroke gain a hit. Existing hits keep their
identity and receive the new velocity. Tint an enabled tile by mixing the
lane background and current accent equally. Inset the full-accent level by
one point from the tile sides and bottom. Use square top corners and one-point
bottom radii. Scale the level to the tile height minus four points so a
28-point tile shows a 19-point level at velocity 100. Use a contrasting number
where space permits and the theme's muted accent for the current-step outline.
Use the lower editor divider's vertical resize cursor when the pointer is
inside an editable Velocity tile and throughout a Velocity stroke. On release
or cancellation, use the hover cursor for the pointer's current location.
Keyboard activation on an empty tile adds a hit at 100. The context menu still
supports numeric entry.

### Commit and cancel

Preview changes in the lower grid during the stroke. On primary release,
replace the active clip's pattern once through the existing immutable source
edit and undo history. The clip can share its previous source with other clips.
Escape, focus loss, a changed editing context or an intervening project edit
cancels the stroke. Retain keyboard toggles and the velocity context menu.
Automatic audition previews one added hit at its final velocity on release if
the stroke enables any steps.

The provided reference shows the lane-and-step interaction. Its exact colors, controls, spacing, and highlighted areas are not requirements.

![User-provided reference showing beat lanes and step toggles](../assets/beat-editor-reference.png)

### Pattern length and trigger duration

BQ02's length and resolution policy was resolved on 2026-10-11 through B14–B16. Pattern length defines the shared grid's extent; resolution defines the time between steps. Trigger duration defines how long an enabled step keeps a note or hit active. Different trigger durations do not give lanes different grid lengths or resolutions.

Customizable step trigger-duration modes remain future work. The MVP sends note-off after one step; source behavior follows normal instrument settings, including Sampler One-shot/Gate, with retrigger replacement and simple lane stops. The until-next-trigger mode and user-selectable duration modes follow later. Grid edits retain hidden steps under B35; stop fades use the shared 5 ms duration.

Lane stops use trigger events. Audio sidechains and shared-effect sends are deferred beyond the Beat MVP.

### Lane stop connections

Users can connect a triggering lane to a lane that it stops. For example, connect the closed hi-hat lane to the open hi-hat lane: when a closed hi-hat step triggers, it stops the open hi-hat and plays the closed hi-hat. B17 defines the lane stop feature; B21 includes simple stop connections in the MVP.

This connection uses trigger events rather than sending one lane's audio through another. Initially the target lane has at most one active voice. Stop it with a short fade. If both connected lanes trigger at the same time, the stopping lane wins: its hit plays and the target hit is suppressed. Use the shared 5 ms stop fade. Reject self-links, duplicate targets, missing targets and cycles. Apply mute/solo before compiling trigger intents. All remaining intents issue their stops before simultaneous hits are admitted, including intents whose hits another lane suppresses. This keeps chained stops independent of display order. Selecting affected voices becomes a later question when subtrack polyphony is added.

## Pattern sources and clip editing

BQ01 was resolved on 2026-10-11 through B10–B11. Audio files, MIDI patterns, and beat patterns use the same clip-source model. Clips reference a source and hold their own placement, source range, and loop settings. Trimming or looping a pattern clip preserves the complete underlying pattern, just as those operations preserve an audio file.

Multiple clips can reference the same pattern source. A pattern edit creates a new source with a new identity for the clip being edited. Other clips keep the original source. For example, if clips A and B reference pattern P, editing A creates P2 for A; B continues to reference P. Trimming or looping A changes neither P nor P2.

Pattern length and resolution follow B14–B15. Changing these settings edits the pattern source and follows the new-source rule in B11. The edited clip and selected lane remain the active context when moving between Timeline and Instrument, as specified in B22. Pattern sources own immutable step data; tracks and lanes own instrument/effect setups under D26 in the unit design. Changing a lane instrument or its effects changes processing for clips using that track/lane; editing pattern content still creates a new source for only the edited clip.

## Proposed architecture

### Shared unit processing

Use the same unit core and graph runtime for beat lanes and regular MIDI tracks. The Timeline editor pane changes pattern events. Instrument configures the selected lane’s sources, effects, and modulators. Both use the same saved subtrack identities and state.

Enabled steps produce note events for their subtrack instruments. Each instrument reuses the existing source-layer model, including sample-based sources referencing shared project audio assets. Every subtrack initially has one voice; subtrack polyphony can follow later. The MVP uses per-step velocity and one trigger-pitch setting per subtrack. Send note-off after one step and use the instrument's normal source/envelope lifecycle. Sampler One-shot may continue after note-off; this is a source setting, not a subtrack type. New triggers replace the active voice. Future duration modes follow B16. Value defaults, release details, and source-unit limits within an instrument remain implementation choices.

### Routing

The accepted MVP signal path is steps → lane source/instrument → lane gain/pan → serial subtrack effects → summed subtrack outputs → overall beat Output → serial beat-track effects → track gain/pan → track mix. The beat parent has a mixer strip that controls the beat as a whole, followed by expandable subtrack strips. The Timeline editor pane, Instrument, and Mixer share subtrack mix settings. Instrument provides subtrack layers and local modulators. The shared Effects Lane shows the selected subtrack or parent chain. D23 in the [Units MVP scope](../architecture/modular-audio-units.md#accepted-units-mvp-scope) describes project track and Master gain/pan placement.

The MVP uses serial lane/track effect paths and lane stop events. Instrument and modulation graphs may branch internally under the accepted Units scope. Parallel lane/track effect paths, shared-effect sends, and audio sidechains are deferred. Their design remains separate from the accepted lane stop connections.

### Patterns and timing

Keep pattern source data separate from clip placement and editing metadata. Clip copies can share the same source; trims and loops change only clip metadata. When a pattern edit is committed, publish the new source and the edited clip's source reference together. Source creation or preparation failure must retain the original source reference and pattern. Persistence must preserve both the original and edited sources while clips reference them.

Schedule step events from project musical time and convert them to sample offsets through the shared engine. UI frame timing must not drive playback. Use the same event scheduling and unit processing for live playback and export.

## Question status and remaining details

The Beat MVP scope was accepted on 2026-10-11. Preserve the question IDs as decision history; the original scope questions are resolved for the MVP.

| ID | Status | Decision |
| --- | --- | --- |
| BQ01 | Resolved. | Clip sources and isolated pattern edits: B10–B11. |
| BQ02 | Resolved for MVP. | Shared user-set grid, defaults, and choices: B14–B15 and B24. |
| BQ03 | Resolved for MVP. | On/off, velocity, and lane pitch: B19. Other step controls are deferred. |
| BQ04 | Resolved for MVP. | One voice, fixed duration rules, retrigger replacement, fading lane stops, and stopping-lane priority: B18 and B20–B21. |
| BQ05 | Resolved. | The Timeline editor pane edits patterns. Instrument configures independent subtrack instruments; Mixer controls tracks: B05–B07 and B25. |
| BQ06 | Resolved for MVP. | The Timeline editor pane follows the clip type. Clip and subtrack selection persist between Timeline and Instrument. Source replacement keeps instrument identity (B22 and B25). |
| BQ07 | Resolved for MVP. | Lane controls, both effect levels, and serial routing: B12–B13 and B23. Advanced audio routing is deferred. |

The [shared model contract](beat-model.md) fixes velocity at 1–127, a default enabled-hit velocity of 100, trigger pitch 60, retained hidden steps, subtrack mute/solo and acyclic stop links. Parent-track mute/solo remains in the existing track bus path. Selection fallback and editor pane navigation follow the implemented [selection and Instrument ownership contract](beat-model.md#ui-and-acceptance); native platform acceptance remains open. General MIDI-track voice behavior and gain/pan placement are resolved in the [Units MVP scope](../architecture/modular-audio-units.md#accepted-units-mvp-scope); polyphonic beat subtracks remain deferred.

## Implementation sequence

Use the [beat tracks and editor plan](beat-tracks-plan.md) for Stages 0–6: contracts, shared models/storage, preparation/rendering, creation/navigation, the beat editor pane, grouped Instrument, and integrated acceptance. Versioned containers and immutable embedded patterns now use Project/Asset, transactional edits, history, source collection and worker audio preparation. The engine compiles beat instruments into its existing instrument/bus runtime. Creation, beat editor rows, and grouped Instrument lanes are connected. Automated checks are recorded in validation; native platform acceptance remains open.

## Placement decision history

On 2026-10-12, D33 split the former Units view into Instrument and Effects and excluded beat processing from Instrument until a dedicated design existed. Later view changes removed the standalone Effects view. On 2026-10-31, B27–B33 explicitly place beat subtrack processing in Instrument, including per-subtrack LFO and Envelope sublanes. B33 also replaces the earlier audio/MIDI lane classification in B03 and its creation/conversion rules. Trigger duration now follows instrument source/envelope settings rather than a lane-type distinction. These current requirements supersede the old placement restriction; existing source, voice, routing and immutable-pattern requirements still apply.

## Validation criteria

Verify that a beat track owns one beat instrument and exposes one output bus after lane processing. Lane source settings, controls, voices, and stop connections must remain independent. Parent effects and gain/pan process the combined output. Verify that pattern edits preserve source isolation and do not change the instrument setup.

Check on/off step scheduling, independent lane sources/effects, subtrack instruments using different source units, tempo changes, loop boundaries, pattern save/reopen, and playback/export consistency. Verify one instrument and at most one active voice per lane, different instruments across lanes, and simultaneous playback of separate lanes. Verify that Mixer exposes the parent and expandable subtrack strips with shared controls and project-wide Solo routing, lane sources/effects/modulators are controlled through the Instrument view, and the Timeline editor pane handles beat pattern editing. Test voice replacement, one-step instrument note-off, source trigger modes and sample tails, and serial lane/track routing. Add multiple-voice and stealing checks when subtrack polyphony is implemented. Preserve the modular runtime's callback, preparation, and atomic-publication rules.

Verify independent lane controls and effect state. Check that each subtrack's effects follow its instrument Output gain and pan and the parent track's effects process the combined lane output before track gain/pan. Verify that Instrument exposes both levels and Mixer exposes the parent and expandable subtrack strips.

Verify per-step velocity, one fixed trigger pitch per subtrack, and gain/pan/mute/solo controls. Check that the first beat pattern fits in the Timeline editor. Check that opening another beat clip keeps the view and establishes the correct editing context, including clips with subtrack instruments using different source units. Verify that switching to Instrument preserves its clip/lane selection. All subtracks are instruments; changing their source units does not convert a subtrack type.

Verify user-set pattern length and resolution apply to every lane. Check save/reopen and source isolation when these settings change. Test the one-bar/four-steps-per-beat default and every accepted length/resolution. Verify one-step instrument note-off and simple lane stops across pattern and clip-loop boundaries. Add tests for user-selectable duration modes when that later feature is implemented.

Verify the open/closed hi-hat example: triggering the connected closed hi-hat lane stops the open hi-hat and plays its own hit. Check that unconnected lanes are unaffected and save/reopen preserves the connection. Verify the short stop fade and stopping-lane priority for simultaneous triggers; add affected-voice checks with future subtrack polyphony.

For both MIDI and beat pattern sources, verify that two clips can share one source; trimming and looping preserve it; editing one clip's pattern creates a new source without changing the other clip; and save/reopen retains both source identities and clip references. Verify rollback if new-source preparation fails.

## Decision record maintenance

Keep B01–B36 as confirmed requirements and accepted choices. B34–B35 were confirmed on 2026-10-31. Add accepted design choices with a decision date and rationale. Keep proposals and open questions separate from implementation and validation results.

Related documents: [modular audio units](../architecture/modular-audio-units.md), [scope and roadmap](../architecture/mvp-scope.md), [repository guidelines](../../AGENTS.md), and [validation history](../validation/README.md).

## Compact lower editor layout

The lower editor uses one horizontal topbar for Bars, resolution and shared
fit/zoom controls. Add beat subtrack is the shared right-pinned Plus button in the
left Beat subtracks header. These controls do not occupy the
step canvas. Subtrack lanes are 32 points high. Each header uses `[name] [M] [S] [pan] [gain] [meter]` on one row, with the
track panel's six-point control/group gaps and four-point gap between the standard pan/gain slots. A single shared musical ruler starts
at the step grid's left edge, after the subtrack header column. Step boundaries
use the same project-frame transform as the ruler, including zoom and scroll.
There is no second pattern ruler.

Reuse `meters::stereo_panel_with_content` and `meters::reset_on_click` for the
Beat editor subtrack meter. Timeline, Mixer, the Beat editor and Instrument
Tracks share the `(subtrack ID, instrument Main ID)` handle. It measures the
subtrack instrument Output after its gain and pan, before the separate subtrack
effects chain.
Do not create another monitor or analyze audio in the UI. Keep the shared two
eight-point rails, four-point channel gap, green/red track palette, dBFS mapping,
tooltips and stereo clipping reset. Reserve the meter at the right seven-point
inset after Gain. The thin beat editor row retains two-point vertical insets and its
existing control/step alignment; Instrument retains its normal header geometry.
Unavailable output displays empty rails. When playback stops, live levels
decay and held peaks remain until reset. Meter clicks must not change project
data, add hits, or start subtrack reordering.

## Selected subtrack and final Output

Instrument uses the [Tracks hierarchy](instrument-tracks.md). Beat parents disclose subtrack headers. A selected subtrack uses the standard MIDI instrument body without group indentation or a surrounding group header. Cache presentation state by owner, but expose drop geometry only for the visible owner. Selecting another owner clears hidden layer selection. Keep all processing state in the shared project.

Selecting the beat parent shows the standard empty instrument pane. Use the parent Effects Lane for catalog effects and keep the parent as the arrangement target. Saved Output mix and Macro settings remain in the processing graph. Source and sample navigation select the matching subtrack when opening a nested instrument. Parent disclosure shows or hides its subtrack headers.

Layer selection belongs to the Instrument view, even though per-subtrack UI state
is cached separately. A plain primary interaction within a subtrack clears
layer/provider/Output selections in the other cached owners before painting their
outlines. Keep selection within the clicked owner for existing same-owner drag
and Shift rules. Changing owners clears hidden owners’ layer selections, including final beat Output. Only the active subtrack can initialize a default layer selection. View-level Escape
clears both current and cached layer selections. Preserve IDs, settings, project
data, history and dirty state; do not treat popup clicks as background ownership.

## Pattern selection and editing

Double-click an empty beat lane in the arrangement to create a pattern.
Double-click a beat clip to open the editor pane. With
no selected clip, show the selection prompt, subtrack controls and standalone
audition. The arrangement stays visible above the editor pane.

Show only the clip range from its visible start to its exclusive end. Keep
unlooped steps at source scale and use local reference frames for looped clips.
Use the clip stretch and source offset to locate visible steps. For looped clips
also apply the repeat length and phase. Clip partial cells at the clip and
repeat boundaries. Keep trimmed-out steps in the saved source. Show the first
complete pass as editable and the other passes as dimmed, read-only ghosts. If there is no
complete pass, make the first visible occurrence of each step editable. Ghosts
share source hit and velocity previews, and have no widget or stroke hit area.
Edit steps through `ReplaceBeatPattern` and preserve clip timing and other
source users.

The lower viewport fits its first pattern. It then retains time zoom, horizontal
scroll, and subtrack scroll across clip and track selection, editor switches,
and close and reopen. A shorter grid can show empty space at the saved position.
Each double-click on an arranged beat clip applies Fit Clip to the selected
pattern on the time axis. The ruler starts at 1.1
and uses the shared musical tick painter. The upper ruler owns
project seeking and loop selection. Show the playhead in the current loop pass.
Subdivision captions and beat spacing follow source ticks and the project time
signature.

The macOS editor uses the same visible clip range and editable pass rules.
Repeated steps use dimmed active and inactive cells. The ruler, step grid,
and playhead share a horizontal origin and scroll offset.

Index immutable steps by asset ID, prepare only the selected source and cull
rows/slots before creating widgets. Source edits update playback repetitions of
that clip; other users retain their previous content. Keep the selected clip and
both view transforms during edits. Pointer edits require a point inside the painted
tile, with its right edge exclusive. Beat gutters and space after the source must
not activate a nearby step through egui’s extended hit radius. Preserve keyboard
activation, velocity menus and guarded automatic audition.

## Subtrack header and selection

Selected beat editor subtrack rows reuse the track/layer selection palette through
selected_track_background and selected_track_header_background. Paint the lane
fill across the row before cells, and the header fill across the left control
column before controls. Use beat_subtrack_selected membership for every selected
row. Retain normal unselected surfaces, step button states, clipping, shared
background selection and existing interaction/history behavior. Dark/Light/Silver
header fills are #262626 / #F7F7F7 / #E5E5E5; lane fills are #181818 / #F3F3F3 /
#DEDEDE.

Beat editor subtrack headers reuse the compact track `HeaderRows` geometry and shared
`header_row` mix controls. Reserve the full mix region at the right inner inset;
truncate the name in the remaining left region. Name length must not move the
mute/solo buttons or knobs. Keep the standard track control/group/knob spacing.

Instrument clears selected subtrack IDs through the shared view-level
`selection_escape` handler before child widgets process Escape. This includes
disclosure buttons, child controls and catalog focus; leave the event available
for catalog deselection, matching instrument-layer behavior. The beat editor pane uses that same shared view-level Escape path, including after
header control interactions. Remember editor pane text focus so Escape cancels text
drafts before deselection. Keep the primary inspection target, track/clip
selection, project, history and dirty state unchanged when clearing subtracks.
A subsequent idle Escape in Timeline clears clip selection and time-range selection
while retaining the displayed track. Text editing and active
gestures take priority; Escape cancels those without clearing subtrack selection.
Respect disabled UI, focus and existing job/dialog guards.

Subtrack selection uses the shared header/lane background fills without an
accent selection outline, exactly as Tracks and Instrument layers do. Retain
neutral row and control-column dividers and the original row/container geometry.
Paint a single one-point row separator across the header, audition gutter and
step grid at each row boundary, after row fills/controls. Reuse
ControlPanel::row_dividers with a top edge for rows after the first and one
bottom edge on the last row. Clip to the scrolling pane and omit offscreen
separator painting; retain all row bounds for reordering. Continue the ruler's
existing bottom separator across the fixed header column to the left toolbar
edge, on the same bottom-minus-half-point pixel. Return the beat pane bounds
from edit_canvas to edit_view. Paint the extension from the full-width parent
painter after the canvas; expanding a canvas painter's clip does not expose the
fixed header column. Restore the neutral header-column right divider from that
same parent after row backgrounds, so selected fills cannot cover it. Keep both
lines fixed to the pane and retain a single boundary pixel. Validate clip-rect
coverage at the visible line and divider paint order, not geometry alone.



Beat editor subtrack selection covers the whole header panel. A primary press in empty
space or on a control selects that row using shared plain/Shift selection. Name
clicks use their existing handler once; do not toggle Shift membership twice.
The background senses clicks below child widgets so padding cannot activate an
adjacent step. Controls retain pointer and keyboard actions; only blank panel
clicks claim header keyboard focus. Control presses do not grant header-only Delete.
Selection alone must not edit the project, dirty state or clip/track selection.

Beat subtrack renaming in the beat editor pane and Instrument uses `rows::name_input`, shared
with track and Instrument layer names. Keep the same font, full available width, standard control
height, input frame/padding and initial full-name Unicode selection. Track Mixer
headers retain their smaller font through the helper argument. Reuse
`inline_edit_action`: Enter commits, Escape, window/field focus loss or disabled
UI cancels. Keep beat empty-name rejection and transactional `BeatEdit::Rename`.
In the beat editor pane, the header background also starts renaming on double-click. Child
mix controls and meters retain their own input ownership; do not intercept their
double-clicks for rename. Opening a name input does not edit the project.

## Audition and scrolling

The beat editor pane places subtrack header rows inside its existing left control panel, beneath
the Beat subtracks header and aligned with their step rows. One lower-pane
vertical ScrollArea spans that column and the right step canvas; do not maintain
separate scroll positions. Remove the old advice block. Retain the shared
`track_overview::LABEL_WIDTH` gutter (52 points) between the panel and steps,
matching MIDI and Audio. Offset both ruler and cells by that width and exclude
it from source fit/zoom and viewport calculations. Reuse the MIDI ruler
headphones button and session audition toggle in this gutter. Enabling a step
previews its subtrack at velocity 100, saved trigger pitch plus clip transpose,
and saved resolution; removing or clicking disabled steps remains silent.
Prepare one isolated beat hit on the existing latest-request audition worker
through the normal subtrack, beat Output and ancestor bus renderer. Keep mute,
local solo, gain/pan and source preparation. Send normal note-off at the
one-step gate, capped at eight seconds. Keep the prepared trigger duration for
Note timing. Render one second of source release and effect tails after the
gate, with the usual audition boundary fades.
Never change live project data or transport for previews. Toggle-off, view/track
changes, edits, Escape and existing job/dialog/focus guards cancel stale previews.
Reuse `instrument_lanes_header` for the Beat subtracks title and Plus action so
button artwork, size, right inset, enablement and tooltip match Instrument.

The beat lower pane reuses `editor_scrollbar` with the standard
`editor_content_scrollbar` identity, while the content viewport is active. Pin it
to the canvas bottom, aligned with the ruler's left gutter. Reserve
`SCROLLBAR_HEIGHT` below the shared header/step vertical scroll area so row hit
areas and its vertical scrollbar cannot cover the horizontal control. Horizontal
scrolling changes only the lower content clock; retain arrangement zoom and scroll,
header positions and project/track/clip state. No selected clip means no pattern
cells. Use the shared scrollbar's styling and interaction guards.

In the Timeline editor, paint the divider between the audition gutter and
step grid from below the ruler to the bottom of the pane. Paint it outside
the row scroll area so it extends through the horizontal scrollbar space.

## Hit and clip controls

The step Velocity context popup stays open for clicks inside it. Its standard
drag input supports dragging and click/type/Enter entry, bounded to 1–127.
Velocity edits retain the step's subtrack and tick and create content only for
the active clip; other clips sharing its previous source remain unchanged.

The Trigger pitch context item uses the shared `menus::value_row` action geometry:
standard item padding, height, gaps and outer popup margin, with the note field
pinned to the right inner edge. Reuse the shared note-name mapping and parser,
displaying sharps after the octave (C4, D3#). Accept both D3# and D#3 input.
Retain the MIDI 0–127 range and default 60 (C4), whole-semitone dragging and
transactional `BeatEdit::SetPitch`. Typed input publishes on Enter or field focus
loss; Escape and invalid text preserve the saved pitch.

## Clip length and subdivision

Body-edge drags extend unlooped beat clips through the shared pattern resize
path. Keep frame-based trims and the existing header-edge looping behavior.
Source growth, timing, grid bounds and source isolation follow
[beat body-edge source extension](beat-model.md#beat-body-edge-source-extension).
Allow an arrangement edge press to start a trim, loop or stretch when a step
has keyboard focus. Keep text editing and keyboard shortcut focus guards.

The Length monitor derives its value from the selected clip's visible frame
length, project rate and tempo, rather than `BeatPattern::bars`. Include trims,
stretch and visible repeats. Reuse `transport_monitor_control`,
`musical_sections`, `musical_steps` and `monitor_drag_position` from the transport.
Keep its font, digit spacing, unit color and per-section drag behavior. Duration
counts are zero-based (`0001.00` = one bar); allow half a sample of musical
boundary rounding. The exact seconds/sample duration remains in the tooltip.
Sub-beat trims retain their exact stored frame length despite whole-beat display.

Preview duration during a length drag without changing the project. Release
commits the right edge through `trimmed_clips` for an unlooped clip or
`looped_by`/`resized_clips` for repetitions, then shared `publish_resize`
preparation/history. Escape, focus loss, disabled editing, or changed clip/revision
cancels; cancelled gestures stay cancelled until a new press. Guard other edits
while the length drag is active. Clamp unlooped edits to shared source bounds and
looped edits to one repeat cycle through the timeline limit. Keep stored source
grid bars separate from visible clip duration. This supersedes the earlier Bars
readout.

Subdivision captions and choices measure source step duration against the current
project bar: `resolution.step_ticks * signature.denominator /
(4 * signature.numerator * MIDI_TICKS_PER_BEAT)`. Ignore clip stretch, visible
clip length and pattern bar count. Quarter/Eighth/Sixteenth/ThirtySecond display
1/4, 1/8, 1/16 and 1/32 bar in 4/4; other signatures change captions without
changing source ticks. Keep the stored enum compatible. Choosing a grid edits the
underlying source once and preserves dormant off-grid hits. The toolbar’s
**Clip length** monitor retains its existing visible-clip duration and resize
transaction. The grid follows the clip’s visible bounds.

The native preview uses the signature at the playhead for Clip length,
subdivision labels, the lower ruler, and source beat gutters. The Clip length
readout uses the same vertical drag behavior as the native transport readouts.
Release applies the shared right-edge trim or repeat transaction. Pointer
strokes use the same tile bounds as the painted grid.

## Subtrack audition column and step spacing

The beat editor pane places one standalone audition cell per subtrack inside the existing
52-point gutter, before the time-mapped pattern cells. Its painted button is
16 points wide, empty (no dot), and centered in that gutter. Reuse `beat_step_button`
for its normal button appearance, cell height and external insets. All audition,
source cells use one-point horizontal and two-point vertical insets, with
two-point corner radii. Normal step gaps are two points; add two points at each
side of a source beat boundary for six-point beat gutters. Beat boundaries use
`tick * signature.denominator` modulo `4 * MIDI_TICKS_PER_BEAT`. Cap the additional
inset at one quarter of available cell width at small zoom, and cap the normal
horizontal inset at one quarter of cell width. Empty source buttons use zero text
padding so dense fitted sources cannot expand their hit/paint bounds into adjacent
cells. Remove beat-start dots.
Keep row heights, source timing and shared hover, pressed and focus behavior.
Gutters reduce painted tile width without shifting time boundaries.
Audition cells scroll vertically with their headers and remain fixed during
horizontal pan/zoom. Reuse `ControlPanel::row_left_divider` for one full-height
separator at the pattern grid's left edge, below the ruler and above the scrollbar.

A release click requests the existing bounded beat audition worker for that row;
never mutate source steps, clip/track/subtrack selection, project history or dirty
state. Explicit previews bypass the automatic headphones toggle and work with no
selected or existing pattern. Use selected-clip transpose/source resolution when
available, otherwise zero transpose and the default grid. Reuse the normal beat
instrument/bus renderer and gain/mute/solo behavior. Explicit buttons stream
bounded chunks through the existing held-note audition transport. Reuse the
compiled trigger's pitch, velocity, eligibility and duration, but remove its clip
boundary before starting it. Send normal note-off after the step gate; let the
instrument's envelopes and One-shot/Gate sources own the end. Do not reset voices
at the step edge or impose the old one-second total release limit. Finish only
after voices are idle and output stays below −120 dBFS for one second. This silence
window retains effect tails without buffering the full preview. Instrument controls
can still shorten playback intentionally. Automatic step-edit previews and held
MIDI previews retain their existing duration policies. Keep
all decoding/preparation/rendering on the shared worker path. New requests replace
older previews through the existing latest-request queue. Require a visible beat editor pane, a matching project, track, and revision, and the existing focus, enabled UI, and job and dialog guards.

The native preview pins the audition cells between the subtrack headers and
the source grid. Each header uses the Timeline color strip and inherits the
parent beat track's color. Keep the strip in the header during reorder.
Beat Editor headers share subtrack selection with the other workspaces.
Selecting a row in the Beat Editor keeps the active pattern selected.
Inline rename uses the native track name field. The pane that starts a subtrack rename owns the field even when another pane displays the same row. The context menu duplicates
one row, and the Track shortcut duplicates the selected group in one edit.
Native headers use the shared track Pan and Gain controls and resettable
stereo meter. Native Beat Editor knob drags use the instrument parameter
preview path and commit on release. The editor monitors its subtracks even
if the Timeline beat folder is collapsed. The subtrack header and ruler
share the same fixed height. Dragging a name uses the native strip reorder gesture.
Move the selected rows as a block, animate the other rows, and keep the
headers, steps and repeat previews aligned. Scroll only the editor at its
vertical edges. Commit once at release in the same panel. Escape, focus loss
and outside release cancel the preview.

Use the same fixed row height for each subtrack header, step row and lifted
preview. Keep source steps and repeat drawings in one step row so they use the
same vertical position. Reserve the pinned horizontal scrollbar below the
vertically scrolling rows and align it with the step grid. In the native
editor, reveal it on horizontal scroll or pointer hover and hide it when idle.
Carry the released step preview through the engine response. Keep both the
source and repeat tiles consistent and keep the surrounding controls visually
stable while the step edit is pending.
Draw step cells and repeat previews for the visible horizontal range with a
buffer on both sides. Update that range in pages so a scroll event can move the
existing drawing. Keep the ruler, playhead and scrollbar aligned to the exact
offset. Playback updates the step grid only when the active clip or time
signature changes. Keep step editing and accessibility actions on the grid.

The native context popovers expose Trigger pitch and Velocity directly. Drag
the value or click to enter text. Commit once on drag release, Enter, or valid
field focus loss. Escape cancels the draft. Each committed velocity edit changes
only the hit on the active clip.

## Timeline beat hierarchy — 2026-11-08

Timeline beat parents use the standard group disclosure arrow. New beat tracks
start collapsed. Persist disclosure in Track::group_collapsed through the shared
Edit::SetGroupCollapsed transaction, just like track groups. Disclosure changes
participate in save revisions, dirty state and Undo/Redo. This supersedes the
initial view-only state. Accept the collapse field only on Group and Beat tracks;
keep actual project-track parenting restricted to Group buses. Legacy beat
manifests with no field use the existing serde default (expanded). Timeline and
Instrument share disclosure. Hiding an enclosing track group hides all beat
children and retains the beat parent's expansion choice.

Show one child row per subtrack in canonical order. Reuse GroupPanel indentation,
shared row heights and dividers, and the enclosing parent panel bounds,
including nested track groups. Reuse HeaderRows, joined M/S, Pan/Gain controls,
layer-meter handles, held peaks and reset interaction. Set child header content
spacing to the track frame's six points horizontally and four points vertically;
reserve the meter column with that spacing so M/S, Pan and Gain keep the same
right anchors as normal tracks. Child headers and lanes use
the shared selected colors in all themes. Header clicks select the real parent
track and navigate the shared beat owner; Shift toggles child membership. Escape
clears visible child selection before arrangement selection. Double-clicking the
name uses the shared rename draft and transaction.

Right-click a Timeline child header to open Rename, Duplicate, and Delete
for that child. Use the shared rename draft and the beat edit transaction.
Insert a duplicate immediately after its source. Copy its settings and
outgoing Stops, and give the duplicate and its components fresh identities.
Keep stored beat patterns intact for all three commands.
Reuse the Track shortcuts for Rename, Duplicate, and Delete. Command/Ctrl+R
renames one selected subtrack. Command/Ctrl+D duplicates the selected Timeline
or Beat Editor subtracks in one edit. The Beat Editor header menu groups Rename
and Duplicate first, Trigger pitch and Stops together, and Delete last. The
Duplicate menu action copies the clicked subtrack. Show the shared shortcut
hints on Rename, Duplicate, and Delete in both menus. In the Beat Editor,
retain group deletion when the clicked row is selected.

In Timeline, route M/S and the matching Track menu actions to the selected
subtrack buses when their expanded beat parent is the only selected project
track. Toggle each selected bus independently through one Edit::Batch of
BeatEdit::SetMix edits. Preserve parent mix flags, unselected buses, gain, pan
and source-layer settings. Ignore cached Instrument layer selection. Keep the
standard shortcut guards for text editing, modifiers, held keys, pointer
gestures, dialogs and jobs. Explicit parent-header selection clears child
selection and restores parent scope. Mixer uses the same subtrack scope for selected child strips; parent selection restores whole-track scope.

Child lanes contain only the musical grid. Do not paint beat-hit previews or
create independent clips. Keep child IDs out of lane_bounds and clip placement;
reject clip moves and file drops over child rows. Include child height when
placing new-track previews and computing enclosing group/reorder boundaries.
Effect drops resolve to the subtrack's existing Main bus. Clips remain on the
parent and retain their existing editing behavior. Mixer shows expandable child strips through the [shared strip contract](mixer.md#beat-subtrack-strips).

Validate saved disclosure, legacy defaults, Undo/Redo, nested parent extents, control
isolation, shared owner selection, and rejection of media/clip placement. Native
visual and device checks remain separate from egui regressions.


## Shared subtrack name buttons — 2026-11-08

Track and subtrack names reuse rows::name_button for their full-width, standard
height, frameless selected/hover visuals, truncation and text bounds. Anchor text
to the leading edge with a trailing grow atom and no internal atom gap; do not
center short names inside the full-width button. Beat editor subtrack text starts at
the shared seven-point row inset. Keep stable
text IDs and existing Mixer colors/alignment. Arrangement subtrack rows and beat editor
subtrack rows use the same presentation; inline editing reuses beat_rename_input.
Timeline child clicks retain the parent/owner selection handler. Beat editor name
clicks retain beat_select and its focus handling; exclude the name response from
the outer header press handler so Shift membership toggles once. Single clicks
select without opening Rename. Timeline double-click Rename requires the text
bounds, matching project track names; preserve the beat editor’s existing blank-header
Rename gesture. Tooltips expose the full name. Cursor feedback follows supported
gestures: Timeline children use PointingHand; reorderable beat editor names use Grab.
Do not add Timeline child reordering or change clip selection/model data.

Validate full-name-area hover/click, plain selection, one Shift toggle, unchanged
project/dirty state and no single-click Rename in the arrangement and the beat editor pane in all themes.

## SwiftUI subtrack editing and audition

The native editor uses the shared BeatEdit trigger pitch and Stops
edits. Use the shared Sampler preparation path for a single audio file
or arranged audio clip dropped on a subtrack. Preserve the clip's visible
source mapping and publish the assignment with its prepared audio.
Use the common beat audition renderer for added hits and a direct subtrack
preview. The direct preview stays available when no pattern is selected.
