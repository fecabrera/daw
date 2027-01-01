#ifndef TIMELINE_AUDIO_H
#define TIMELINE_AUDIO_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct TimelineAudio TimelineAudio;

typedef struct {
    uint64_t frame;
    uint64_t waveform_revision;
    bool ready;
    bool playing;
    bool buffering;
    bool can_stop;
    bool can_undo;
    bool can_redo;
    bool project_modified;
    bool recording;
    bool recording_ready;
    bool recording_finalizing;
    bool recording_retained;
} TimelineAudioStatus;

typedef struct {
    float left;
    float right;
    float held_left;
    float held_right;
    bool clipped;
} TimelineAudioLevels;

typedef struct {
    float position;
    float level;
    bool active;
} TimelineAudioPlotPosition;

typedef struct {
    float input;
    float value;
    float peak_input;
    float peak_value;
    bool active;
} TimelineAudioSidechainReading;

typedef enum {
    TimelineAudioMute,
    TimelineAudioSolo,
    TimelineAudioGain,
    TimelineAudioPan,
} TimelineAudioMix;

// Called by one app control thread. The handle owns a worker and its device stream.
TimelineAudio *timeline_audio_open(const char *manifest, const char *preferences);
bool timeline_audio_document(TimelineAudio *audio, const char *request);
char *timeline_audio_source_progress(const TimelineAudio *audio);
bool timeline_audio_cancel_source_operation(const TimelineAudio *audio);
bool timeline_audio_separation_available(void);
typedef struct TimelineSeparationValidation TimelineSeparationValidation;
TimelineSeparationValidation *timeline_audio_separation_validation_new(void);
void timeline_audio_separation_validation_cancel(const TimelineSeparationValidation *progress);
void timeline_audio_separation_validation_free(TimelineSeparationValidation *progress);
char *timeline_audio_validate_separation_model(const char *path, bool coreml, const TimelineSeparationValidation *progress);
double timeline_audio_separation_progress(const TimelineAudio *audio);
double timeline_audio_export_progress(const TimelineAudio *audio);
void timeline_audio_cancel_separation(const TimelineAudio *audio);

char *timeline_audio_take_document_reply(TimelineAudio *audio);
char *timeline_audio_document_snapshot(TimelineAudio *audio);
char *timeline_audio_catalog(void);
char *timeline_audio_demo_manifest(const char *manifest, uint32_t sample_rate_hz, uint32_t buffer_size_frames);
bool timeline_audio_set_devices(TimelineAudio *audio, const char *devices);
bool timeline_audio_set_playback(const TimelineAudio *audio, const char *settings);
void timeline_audio_cache_interaction(const TimelineAudio *audio, bool active);
bool timeline_audio_request_memory_details(const TimelineAudio *audio);
char *timeline_audio_take_memory_details(const TimelineAudio *audio);
char *timeline_audio_take_device_reply(TimelineAudio *audio);
char *timeline_midi_status(const TimelineAudio *audio);
bool timeline_midi_refresh(const TimelineAudio *audio);
bool timeline_midi_configure(const TimelineAudio *audio, const char *preferences);
char *timeline_midi_take_reply(const TimelineAudio *audio);
void timeline_midi_targets(const TimelineAudio *audio, const char *targets);
void timeline_audio_monitor(const TimelineAudio *audio, const char *routes);
void timeline_midi_panic(const TimelineAudio *audio);
void timeline_audio_midi_focus_lost(const TimelineAudio *audio);
bool timeline_audio_record(const TimelineAudio *audio, const char *request);
bool timeline_audio_retry_take(const TimelineAudio *audio);
bool timeline_audio_resolve_recovery(const TimelineAudio *audio, const char *request);
char *timeline_audio_take_recovery_reply(const TimelineAudio *audio);
bool timeline_audio_stop_recovery_storage(const TimelineAudio *audio);
bool timeline_audio_recovery_storage_stopped(const TimelineAudio *audio);
float timeline_audio_recording_peak(const TimelineAudio *audio, const char *id);
char *timeline_audio_recording_recoveries(const TimelineAudio *audio);
char *timeline_audio_take_recording_reply(const TimelineAudio *audio);
char *timeline_audio_take_recording_preview(const TimelineAudio *audio);
void timeline_audio_close(TimelineAudio *audio);
bool timeline_audio_toggle(TimelineAudio *audio);
bool timeline_audio_pause(TimelineAudio *audio);
bool timeline_audio_stop(TimelineAudio *audio);
bool timeline_audio_seek(TimelineAudio *audio, uint64_t frame);
bool timeline_audio_set_tempo(TimelineAudio *audio, uint64_t frame, float bpm);
bool timeline_audio_edit_arrangement(TimelineAudio *audio, const char *request);
char *timeline_audio_preview_tempo(const TimelineAudio *audio, uint64_t frame, float bpm, const char *arrangement);
char *timeline_audio_library_catalog(void);
char *timeline_audio_application_defaults(void);
uint32_t timeline_audio_export_sample_rate(const char *format, uint32_t project_rate, uint32_t explicit_rate);
bool timeline_audio_can_transfer_effect(const TimelineAudio *audio, const char *request);
bool timeline_audio_add_catalog_units(TimelineAudio *audio, const char *request);
bool timeline_audio_can_drop_components(const TimelineAudio *audio, const char *request);
char *timeline_audio_effect_response(const TimelineAudio *audio, const char *effect, const char *band,
                                     const char *preview);
char *timeline_audio_dynamics_curve(float threshold_db, float ratio, float knee_db, float curve, bool expanding);
char *timeline_audio_multiband_eq_response(const char *settings, uint32_t sample_rate);
bool timeline_audio_preview_effect(const TimelineAudio *audio, const char *request);
bool timeline_audio_preview_note_pitch(const TimelineAudio *audio, const char *request);
bool timeline_audio_toggle_effect_band_solo(const TimelineAudio *audio, const char *effect, const char *band);
bool timeline_audio_reset_effect_output(const TimelineAudio *audio, const char *effect);
bool timeline_audio_request_effect_plots(const TimelineAudio *audio, uint64_t revision, const char *requests);
char *timeline_audio_take_effect_plots(const TimelineAudio *audio, uint64_t revision);
bool timeline_audio_loudness_action(const TimelineAudio *audio, const char *effect, bool reset);
char *timeline_audio_effect_modulation(const TimelineAudio *audio, const char *track, const char *effect);
bool timeline_audio_audition_chord(TimelineAudio *audio, const char *track, const char *key);
bool timeline_audio_set_signature(TimelineAudio *audio, uint64_t frame, uint16_t numerator, uint16_t denominator);
char *timeline_audio_take_timing_edit(TimelineAudio *audio);
bool timeline_audio_move_tracks(TimelineAudio *audio, const char *request);
char *timeline_audio_take_track_move(TimelineAudio *audio);
bool timeline_audio_history(TimelineAudio *audio, bool redo);
bool timeline_audio_history_group(TimelineAudio *audio, bool begin);
char *timeline_audio_take_history(TimelineAudio *audio);
bool timeline_audio_loop(TimelineAudio *audio, bool enabled, uint64_t start, uint64_t end);
bool timeline_audio_metronome(TimelineAudio *audio, bool enabled);
bool timeline_audio_master_gain(TimelineAudio *audio, float value);
bool timeline_audio_mix(TimelineAudio *audio, const char *track, const char *subtrack,
                        TimelineAudioMix control, float value);
bool timeline_audio_midi_trim_bounds(const TimelineAudio *audio, const char *clip, bool left,
                                    uint64_t *minimum, uint64_t *maximum);
bool timeline_audio_clip_loop_bounds(const TimelineAudio *audio, const char *clips, bool left,
                                     uint64_t *minimum, uint64_t *maximum);
char *timeline_audio_preview_clips(const TimelineAudio *audio, const char *request);
char *timeline_audio_preview_midi_draw(const TimelineAudio *audio, const char *request);
typedef struct TimelineAudioFileProbe TimelineAudioFileProbe;
TimelineAudioFileProbe *timeline_audio_probe_file(const char *path, uint32_t sample_rate);
const char *timeline_audio_file_probe_result(const TimelineAudioFileProbe *probe);
void timeline_audio_file_probe_free(TimelineAudioFileProbe *probe);
bool timeline_audio_place_clips(TimelineAudio *audio, const char *request);
bool timeline_audio_beat_clip_length_bounds(const TimelineAudio *audio, const char *clip,
                                           uint64_t *minimum, uint64_t *maximum);
char *timeline_audio_copy_clips(const TimelineAudio *audio, const char *selection);
bool timeline_audio_can_paste_clips(const TimelineAudio *audio, const char *token);
bool timeline_audio_paste_clips(TimelineAudio *audio, const char *token, const char *track, uint64_t frame);
bool timeline_audio_clip_command_enabled(const TimelineAudio *audio, const char *request);
char *timeline_audio_take_clip_edit(TimelineAudio *audio);
// Take the prepared source previews once. Release the result with timeline_audio_free_string.
char *timeline_audio_take_waveforms(TimelineAudio *audio);
typedef struct {
    uint64_t offset, length, cycle, phase, source_frames, output_frames;
    bool reversed;
    int8_t transpose;
} TimelineEditorWindow;
typedef struct { float minimum, maximum; } TimelineEditorPeak;
// Supply space for two planes of count peaks. Returns the number of planes written.
size_t timeline_audio_editor_columns(const TimelineAudio *audio, const char *asset,
    TimelineEditorWindow window, size_t first, double frames_per_point,
    size_t count, TimelineEditorPeak *output, bool *pending);
uint64_t timeline_audio_analyze_transients(const TimelineAudio *audio, const char *clips);
void timeline_audio_cancel_transients(const TimelineAudio *audio, uint64_t revision);
char *timeline_audio_take_transients(const TimelineAudio *audio, uint64_t revision);
float timeline_audio_fade_gain(float progress, float level, float position, bool opposing);
TimelineAudioStatus timeline_audio_status(const TimelineAudio *audio);
TimelineAudioLevels timeline_audio_meter(const TimelineAudio *audio, const char *row);
bool timeline_audio_reset_meter(const TimelineAudio *audio, const char *row);
char *timeline_audio_instrument_display(const TimelineAudio *audio, const char *track);
void timeline_audio_monitor_instrument(const TimelineAudio *audio, const char *track);
TimelineAudioLevels timeline_audio_layer_meter(const TimelineAudio *audio, const char *track, const char *layer);
bool timeline_audio_reset_layer_meter(const TimelineAudio *audio, const char *track, const char *layer);
TimelineAudioLevels timeline_audio_effect_input_meter(const TimelineAudio *audio, const char *track, const char *layer);
bool timeline_audio_reset_effect_input_meter(const TimelineAudio *audio, const char *track, const char *layer);
char *timeline_audio_take_error(TimelineAudio *audio);
TimelineAudioPlotPosition timeline_audio_instrument_plot_position(const TimelineAudio *audio, const char *track,
                                                                const char *id, uint8_t kind);
void timeline_audio_monitor_sidechain(const TimelineAudio *audio, const char *route, const char *source, bool enabled);
TimelineAudioSidechainReading timeline_audio_sidechain_reading(const TimelineAudio *audio, const char *route, const char *source);
bool timeline_audio_sidechain_curve(float lower, float upper, bool amplitude, bool invert, float *samples, size_t count);
char *timeline_audio_instrument_modulation(const TimelineAudio *audio, const char *track, const char *owner, const char *component);
bool timeline_audio_can_transfer_components(const TimelineAudio *audio, const char *track, const char *transfer);
float timeline_audio_envelope_progress(uint8_t shape, float position, float amount, bool falling);
void timeline_audio_free_string(char *value);

// Update handles are main-actor owned. Return strings use timeline_audio_free_string.
typedef struct TimelineUpdatesHandle TimelineUpdatesHandle;
TimelineUpdatesHandle *timeline_updates_new(void);
void timeline_updates_free(TimelineUpdatesHandle *updater);
char *timeline_updates_command(TimelineUpdatesHandle *updater, uint32_t command, bool automatic);
char *timeline_updates_install(TimelineUpdatesHandle *updater, bool restart);

void timeline_plugins_dispatch_scan(void);
void timeline_plugins_scan(uint8_t mode);
uint64_t timeline_plugins_pump(const TimelineAudio *audio);
char *timeline_plugins_status(void);
char *timeline_plugins_set_folders(const char *folders);
char *timeline_plugins_editor(const TimelineAudio *audio, const char *unit);
char *timeline_plugins_parameter(const TimelineAudio *audio, const char *unit, uint32_t parameter, double value, uint8_t mode);
bool timeline_plugins_reload(const TimelineAudio *audio, const char *unit);
bool timeline_plugins_take_edit(const TimelineAudio *audio);
char *timeline_plugins_telemetry(const TimelineAudio *audio, const char *unit);
// Scan or edit the theme catalog on a worker. Release the JSON reply with timeline_audio_free_string.
char *timeline_themes(const char *directory, const char *request);
char *timeline_plugins_inputs(const TimelineAudio *audio, const char *unit);
bool timeline_plugins_route(const TimelineAudio *audio, const char *request);

bool timeline_audio_editor_audition(const TimelineAudio *audio, const char *request);
bool timeline_audio_release_audition(const TimelineAudio *audio);

#endif
