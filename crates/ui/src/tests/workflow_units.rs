//! Shared unit projects for the egui and SwiftUI workflow capture runners.
use super::*;
use crate::instrument_workspace::InstrumentSubview;
use daw_core::{BUILTIN_EFFECTS, EffectInstance, InstrumentSettings, ModulationLaneKind};
use daw_unit_core::*;
use serde::Serialize;
use serde_json::{Value, json};

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Page {
    Effects,
    Layer,
    Lfos,
    Envelopes,
    Main,
}

#[derive(Serialize)]
struct Fixture {
    unit: String,
    label: &'static str,
    cases: Vec<Case>,
}

#[derive(Serialize)]
struct Case {
    image: String,
    track: Id,
    page: Page,
    layer: Option<Id>,
    changes: Vec<(String, Value)>,
}

type Change = (String, Value);
type Variant = (String, Vec<Change>);

pub(super) fn capture_units(
    ctx: &egui::Context,
    textures: &mut HashMap<egui::TextureId, ColorImage>,
    output: &Path,
) {
    let root =
        PathBuf::from(std::env::var_os("DAW_WORKFLOW_UNIT_FIXTURES").expect("unit fixture path"));
    fs::create_dir_all(&root).unwrap();
    let fixtures = make_fixtures(&root);
    capture_fixtures(ctx, textures, output, &root, fixtures);
}

fn make_fixtures(root: &Path) -> Vec<Fixture> {
    let mut fixtures = Vec::new();
    for entry in BUILTIN_EFFECTS {
        let unit = format!("effect-{}", entry.key);
        let effect = (entry.make)();
        let state = serde_json::to_value(&effect).unwrap();
        let mut project = project(entry.name);
        let mut scenarios = variants(&unit, &state, "/unit/state");
        if let Some(changes) = effect_structure(&effect) {
            scenarios.push(("added-band".into(), changes));
        }
        if let EffectSettings::MultibandCompressor(settings) = &effect.unit {
            let mut settings = settings.clone();
            while settings.bands.len() < 9 {
                settings.add_band().unwrap();
            }
            scenarios.push((
                "nine-bands".into(),
                vec![("/unit/state/bands".into(), json!(settings.bands))],
            ));
        }
        if let Some(parameter) = sidechain_parameter(entry.key) {
            let source = project.add_track().unwrap();
            project.tracks.last_mut().unwrap().name = "Sidechain source".into();
            let mut route = Modulation::new(parameter);
            route.sidechain = Some(AudioSidechain::new(source));
            route.amount = parameter.limit() * 0.25;
            scenarios.push((
                "sidechain-mapping".into(),
                vec![
                    ("/unit/state/modulation_open".into(), json!(true)),
                    ("/unit/state/modulations".into(), json!([route])),
                ],
            ));
            if entry.key == "compressor" {
                let beat = project.add_beat_track().unwrap();
                let kick = daw_core::BeatSubtrack::new("Kick".into());
                let kick_id = kick.id;
                for (index, row) in [kick, daw_core::BeatSubtrack::new("Snare".into())]
                    .into_iter()
                    .enumerate()
                {
                    project
                        .edit(daw_core::Edit::Beat {
                            track_id: beat,
                            edit: daw_core::BeatEdit::Add {
                                subtrack: Box::new(row),
                                index,
                            },
                        })
                        .unwrap();
                }
                scenarios.extend(
                    [
                        ("beat-all-sidechain", beat),
                        ("beat-subtrack-sidechain", kick_id),
                    ]
                    .map(|(name, source)| {
                        route.id = Id::new_v4();
                        route.sidechain = Some(AudioSidechain::new(source));
                        (
                            name.into(),
                            vec![
                                ("/unit/state/modulation_open".into(), json!(true)),
                                ("/unit/state/modulations".into(), json!([route])),
                            ],
                        )
                    }),
                );
            }
        }
        let mut cases: Vec<_> = scenarios
            .into_iter()
            .map(|(name, changes)| {
                let effect: EffectInstance = changed(&state, &changes);
                let effect = effect.duplicate();
                let track = add_track(&mut project, &name, Page::Effects);
                track.effects.push(effect);
                case(&unit, name, track.id, Page::Effects, None, changes)
            })
            .collect();
        if entry.key == "compressor" {
            let name = "macro-source";
            let track = add_track(&mut project, name, Page::Layer);
            let instrument = track.instrument.as_mut().unwrap();
            instrument.main.macro_module.add();
            let mut route = Modulation::new(sidechain_parameter(entry.key).unwrap());
            route.source = Some(ModulationSourceId {
                layer: instrument.main.id,
                unit: instrument.main.macro_module.controls[0].id,
            });
            let changes = vec![
                ("/unit/state/modulation_open".into(), json!(true)),
                ("/unit/state/modulations".into(), json!([route])),
            ];
            track
                .effects
                .push(changed::<EffectInstance>(&state, &changes).duplicate());
            cases.push(case(
                &unit,
                name.into(),
                track.id,
                Page::Effects,
                None,
                changes,
            ));
        }
        fixtures.push(write_fixture(root, project, unit, entry.name, cases));
    }

    let mut source = daw_project::Session::default();
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/audio/bass.wav");
    let source_track = source.project.add_track().unwrap();
    source.import(&sample, Some(source_track), 0).unwrap();
    let asset = source.project.assets[0].clone();
    let sample_length = asset.decoded_frame_count.min(96_000);
    for entry in daw_core::instrument_catalog::ENTRIES {
        let unit = format!("component-{}", entry.type_id.strip_prefix("daw.").unwrap());
        let page = match entry.provider_lane {
            Some(ModulationLaneKind::Lfo) => Page::Lfos,
            Some(ModulationLaneKind::Envelope) => Page::Envelopes,
            None => Page::Layer,
        };
        let make_instrument = || {
            let mut instrument = InstrumentSettings::default();
            let owner = match page {
                Page::Lfos => instrument.lfo_lane.id,
                Page::Envelopes => instrument.envelope_lane.id,
                _ => instrument.layers[0].id,
            };
            assert!(entry.can_add(&instrument, owner), "{unit}");
            entry.add_to(&mut instrument, owner);
            instrument
        };
        let instrument = make_instrument();
        let scope = match entry.type_id {
            "daw.oscillator" => "/layers/0",
            "daw.lfo" => "/lfo_lane/lfos/0",
            "daw.envelope" => "/envelope_lane/envelopes/0",
            "daw.macro" => "/layers/0/macro_module",
            "daw.sampler" | "daw.granulizer" => "/layers/0/sampler",
            "daw.noise" => "/layers/0/noise",
            "daw.amplitude" | "daw.amplitude-envelope" => "/layers/0/amplitude",
            _ => panic!("Choose a fixture scope for {unit}"),
        };
        let state = serde_json::to_value(&instrument).unwrap();
        let mut project = project(entry.name);
        let mut scenarios = variants(&unit, &state, scope);
        match entry.type_id {
            "daw.oscillator" | "daw.macro" | "daw.lfo" | "daw.envelope" => {
                let mut additional = make_instrument();
                let (owner, field) = match page {
                    Page::Lfos => (additional.lfo_lane.id, "/lfo_lane/lfos"),
                    Page::Envelopes => (additional.envelope_lane.id, "/envelope_lane/envelopes"),
                    _ if entry.type_id == "daw.macro" => {
                        (additional.layers[0].id, "/layers/0/macro_module/controls")
                    }
                    _ => (additional.layers[0].id, "/layers/0/oscillators"),
                };
                entry.add_to(&mut additional, owner);
                let value = serde_json::to_value(additional).unwrap();
                scenarios.push((
                    "multiple-controls".into(),
                    vec![(field.into(), value.pointer(field).unwrap().clone())],
                ));
            }
            _ => {}
        }
        if instrument.layers[0].sampler.is_some() {
            project.assets.push(asset.clone());
            let loaded = vec![
                (
                    format!("{scope}/input"),
                    json!(SamplerInput {
                        reversed: false,
                        asset_id: asset.id,
                        name: "Demo bass".to_owned(),
                        source_offset_frame: 0,
                        length_frames: sample_length,
                        repeat: None,
                        stretch: None,
                    }),
                ),
                (format!("{scope}/end_frame"), json!(sample_length)),
            ];
            for (name, changes) in &mut scenarios {
                if name != "default" {
                    changes.extend(loaded.clone());
                }
            }
            scenarios.push(("sample-loaded".into(), loaded.clone()));
            let mut reversed = loaded;
            reversed[0]
                .1
                .as_object_mut()
                .unwrap()
                .insert("reversed".into(), json!(true));
            scenarios.push(("sample-reversed".into(), reversed));
        }
        let mut cases: Vec<_> = scenarios
            .into_iter()
            .map(|(name, changes)| {
                let instrument: InstrumentSettings =
                    changed(&serde_json::to_value(make_instrument()).unwrap(), &changes);
                let layer = matches!(page, Page::Layer).then_some(instrument.layers[0].id);
                let track = add_track(&mut project, &name, page);
                track.instrument = Some(instrument);
                case(&unit, name, track.id, page, layer, changes)
            })
            .collect();
        if entry.supports_main() {
            let mut instrument = InstrumentSettings::default();
            let owner = instrument.main.id;
            entry.add_to(&mut instrument, owner);
            let track = add_track(&mut project, "main", Page::Main);
            track.instrument = Some(instrument);
            cases.push(case(
                &unit,
                "main".into(),
                track.id,
                Page::Main,
                None,
                Vec::new(),
            ));
        }
        fixtures.push(write_fixture(root, project, unit, entry.name, cases));
    }

    let unit = "instrument-lanes";
    let mut workspace = project("Instrument Lanes");
    let track = add_track(&mut workspace, "Instrument", Page::Layer);
    let mut instrument: InstrumentSettings = OscillatorSettings::default().into();
    instrument.layers[0].name = "Layer 1".into();
    instrument.main.macro_module.add();
    let layer = instrument.layers[0].id;
    track.instrument = Some(instrument);
    let track = track.id;
    let cases = [
        ("overview", Page::Main, None),
        ("layer", Page::Layer, Some(layer)),
        ("lfos-empty", Page::Lfos, None),
        ("envelopes-empty", Page::Envelopes, None),
    ]
    .map(|(name, page, owner)| case(unit, name.into(), track, page, owner, Vec::new()))
    .into();
    fixtures.push(write_fixture(
        root,
        workspace,
        unit.into(),
        "Instrument Lanes",
        cases,
    ));

    serde_json::to_writer_pretty(
        fs::File::create(root.join("index.json")).unwrap(),
        &fixtures,
    )
    .unwrap();
    fixtures
}

fn capture_fixtures(
    ctx: &egui::Context,
    textures: &mut HashMap<egui::TextureId, ColorImage>,
    output: &Path,
    root: &Path,
    fixtures: Vec<Fixture>,
) {
    for fixture in fixtures {
        let mut app = DawUi {
            session: daw_project::Session::open(&root.join(&fixture.unit)).unwrap(),
            ..Default::default()
        };
        let mut prefs = app.settings();
        prefs.theme = settings::ColorTheme::Graphite;
        app.set_settings(ctx, prefs);
        for scenario in fixture.cases {
            app.select_track(scenario.track, false);
            let subview = match scenario.page {
                Page::Effects => {
                    app.set_view_mode(ViewMode::Timeline, ctx);
                    app.set_effects_lane_visible(true);
                    InstrumentSubview::All
                }
                Page::Layer => InstrumentSubview::Layer,
                Page::Lfos => InstrumentSubview::Lfos,
                Page::Envelopes => InstrumentSubview::Envelopes,
                Page::Main => InstrumentSubview::All,
            };
            if !matches!(scenario.page, Page::Effects) {
                app.set_view_mode(ViewMode::Instrument, ctx);
                app.instrument_subview = subview;
                app.instrument_ui.layer_page = scenario.layer;
            }
            capture_case(&mut app, ctx, textures, output, &scenario.image);
            if scenario.image.ends_with("/default.png") {
                let unit = match fixture.unit.as_str() {
                    "component-oscillator" => daw_core::InstrumentComponent::Oscillators,
                    "component-amplitude-envelope" => daw_core::InstrumentComponent::Amplitude,
                    _ => continue,
                };
                let menu_ctx = super::super::context();
                menu_ctx.set_pixels_per_point(ctx.pixels_per_point());
                let mut menu_textures = HashMap::new();
                let name = format!("{}-context-menu", fixture.unit);
                capture_case(
                    &mut app,
                    &menu_ctx,
                    &mut menu_textures,
                    output,
                    &format!("{name}-closed.png"),
                );
                let (_, _, header) = app
                    .instrument_ui
                    .component_bounds
                    .iter()
                    .rev()
                    .find(|(owner, component, _)| {
                        Some(*owner) == scenario.layer && *component == unit
                    })
                    .expect("visible unit header");
                let pos = super::super::unit_title_point(*header);
                capture_ui_frames(
                    &menu_ctx,
                    &mut menu_textures,
                    output,
                    &name,
                    [1600, HEIGHT],
                    &mut |frame| {
                        if frame < 2 {
                            vec![
                                egui::Event::PointerMoved(pos),
                                egui::Event::PointerButton {
                                    pos,
                                    button: egui::PointerButton::Secondary,
                                    pressed: frame == 0,
                                    modifiers: Default::default(),
                                },
                            ]
                        } else {
                            Vec::new()
                        }
                    },
                    |ui| show_capture_app(&mut app, ui),
                );
                assert!(egui::Popup::is_any_open(&menu_ctx), "{name} at {pos:?}");
            }
        }
    }
}

fn capture_case(
    app: &mut DawUi,
    ctx: &egui::Context,
    textures: &mut HashMap<egui::TextureId, ColorImage>,
    output: &Path,
    image: &str,
) {
    capture_ui_at_size(
        ctx,
        textures,
        output,
        image.strip_suffix(".png").unwrap(),
        [1600, HEIGHT],
        Vec::new(),
        |ui| show_capture_app(app, ui),
    );
}

fn project(name: &str) -> daw_core::Project {
    daw_core::Project {
        name: name.into(),
        tracks: Vec::new(),
        ..Default::default()
    }
}

fn add_track<'a>(
    project: &'a mut daw_core::Project,
    name: &str,
    page: Page,
) -> &'a mut daw_core::Track {
    let id = if matches!(page, Page::Effects) {
        project.add_track()
    } else {
        project.add_midi_track()
    }
    .unwrap();
    let track = project
        .tracks
        .iter_mut()
        .find(|track| track.id == id)
        .unwrap();
    track.name = name.replace('-', " ");
    track
}

fn effect_structure(effect: &EffectInstance) -> Option<Vec<Change>> {
    let bands = match &effect.unit {
        EffectSettings::MultibandEq(settings) => {
            let mut bands = settings.bands.clone();
            bands.push(MultibandEqBand {
                frequency_hz: 3400.0,
                gain_db: 4.0,
                ..Default::default()
            });
            json!(bands)
        }
        EffectSettings::MultibandCompressor(settings) => {
            let mut settings = settings.clone();
            settings.add_band().unwrap();
            json!(settings.bands)
        }
        _ => return None,
    };
    Some(vec![("/unit/state/bands".into(), bands)])
}

fn sidechain_parameter(key: &str) -> Option<ModulationParameter> {
    match key {
        "compressor" | "expander" => Some(ModulationParameter::CompressorThreshold),
        "filter" | "auto-filter" => Some(ModulationParameter::Frequency),
        _ => None,
    }
}

fn case(
    unit: &str,
    name: String,
    track: Id,
    page: Page,
    layer: Option<Id>,
    changes: Vec<Change>,
) -> Case {
    Case {
        image: format!("units/{unit}/{name}.png"),
        track,
        page,
        layer,
        changes,
    }
}

fn write_fixture(
    root: &Path,
    project: daw_core::Project,
    unit: String,
    label: &'static str,
    cases: Vec<Case>,
) -> Fixture {
    project
        .validate()
        .unwrap_or_else(|error| panic!("{unit}: {error}"));
    let directory = root.join(&unit);
    fs::create_dir(&directory).unwrap();
    serde_json::to_writer(
        fs::File::create(directory.join("project.json")).unwrap(),
        &project,
    )
    .unwrap();
    if project.assets.iter().any(|asset| asset.is_file_audio()) {
        collect_fixture_sources(&directory);
    }
    Fixture { unit, label, cases }
}

fn changed<T: serde::de::DeserializeOwned>(state: &Value, changes: &[Change]) -> T {
    let mut next = state.clone();
    for (pointer, value) in changes {
        *next
            .pointer_mut(pointer)
            .unwrap_or_else(|| panic!("Missing fixture setting {pointer}")) = value.clone();
    }
    serde_json::from_value(next).unwrap_or_else(|error| panic!("{changes:?}: {error}"))
}

fn variants(unit: &str, state: &Value, scope: &str) -> Vec<Variant> {
    let mut variants = vec![("default".into(), Vec::new())];
    if let Some(fields) = edited_settings(unit) {
        let changes = fields
            .iter()
            .map(|(field, value)| (format!("{scope}/{field}"), json!(value)))
            .collect();
        variants.push(("edited".into(), changes));
    }
    collect_variants(
        unit,
        state.pointer(scope).unwrap(),
        scope,
        scope,
        &mut variants,
    );
    variants
}

/// Representative continuous control changes shown together on one unit strip.
fn edited_settings(unit: &str) -> Option<&'static [(&'static str, f64)]> {
    Some(match unit {
        "effect-equalizer" => &[("bands/0/gain_db", 5.0), ("bands/2/gain_db", -4.0)],
        "effect-drive" => &[("gain", 0.62), ("tone", 0.65), ("dry_wet", 0.75)],
        "effect-filter" | "effect-auto-filter" => &[("frequency_hz", 2400.0), ("q", 1.4)],
        "effect-compressor" | "effect-expander" => {
            &[("threshold_db", -24.0), ("ratio", 4.0), ("attack_ms", 40.0)]
        }
        "effect-ott" => &[("dry_wet", 0.55), ("bands/0/depth", 0.4)],
        "effect-limiter" => &[("input_db", 5.0), ("ceiling_db", -2.0)],
        "effect-direction-mixer" => &[("direction_degrees", 35.0), ("spread", 0.6)],
        "effect-stereo-spread" => &[("lower_intensity", 0.5), ("upper_intensity", 0.8)],
        "effect-bitcrusher" => &[("drive_db", 6.0), ("dry_wet", 0.6)],
        "effect-saturator" | "effect-exciter" => &[("dry_wet", 0.45), ("level_db", -5.0)],
        "effect-multiband-equalizer" => &[
            ("bands/0/frequency_hz", 1500.0),
            ("bands/0/gain_db", 6.0),
            ("bands/0/q", 2.0),
        ],
        "effect-chorus" => &[("delay_ms", 20.0), ("dry_wet", 0.65)],
        "effect-harmonic-lift" => &[("bands/0/gain_db", 4.0), ("dry_wet", 0.55)],
        "effect-plate-reverb" | "effect-ambient-reverb" => {
            &[("decay_seconds", 3.5), ("dry_wet", 0.65)]
        }
        "effect-multiband-compressor" => &[("bands/0/threshold_db", -27.0), ("bands/0/ratio", 5.0)],
        "effect-shimmer-reverb" => &[("predelay_ms", 75.0), ("dry_wet", 0.6)],
        "effect-transient-shaper" => &[("attack_db", 4.0), ("sustain_db", -6.0)],
        "component-oscillator" => &[("oscillator_level_db", -8.0), ("oscillators/0/cents", 12.0)],
        "component-envelope" => &[
            ("settings/attack/time_ms", 260.0),
            ("settings/sustain", 0.55),
        ],
        "component-lfo" => &[("settings/depth", 0.55), ("settings/phase_degrees", 90.0)],
        "component-amplitude" => &[("level", 0.57)],
        "component-macro" => &[("controls/0/settings/value", 0.65)],
        "component-sampler" => &[("gain_db", -7.0)],
        "component-granulizer" => &[("granulizer/size_ms", 105.0), ("granulizer/position", 0.45)],
        "component-noise" => &[("color", 0.4), ("level_db", -10.0)],
        "component-amplitude-envelope" => {
            &[("contour/attack/time_ms", 240.0), ("contour/sustain", 0.65)]
        }
        _ => return None,
    })
}

fn collect_variants(
    unit: &str,
    state: &Value,
    scope: &str,
    path: &str,
    variants: &mut Vec<Variant>,
) {
    match state {
        Value::Object(fields) => {
            for (key, value) in fields {
                if [
                    "present",
                    "muted",
                    "soloed",
                    "collapsed",
                    "effects",
                    "envelopes",
                    "lfos",
                    "macro_module",
                    "amplitude",
                    "sampler",
                    "component_order",
                ]
                .contains(&key.as_str())
                    && matches!(value, Value::Object(_) | Value::Array(_))
                {
                    continue;
                }
                if matches!(key.as_str(), "present" | "soloed")
                    || (unit == "component-oscillator"
                        && path == scope
                        && matches!(key.as_str(), "muted" | "collapsed" | "gain_db" | "pan"))
                {
                    continue;
                }
                let pointer = format!("{path}/{key}");
                let mut values = choices(unit, key, &pointer);
                if let Some(enabled) = value.as_bool() {
                    values.push(json!(!enabled));
                }
                for choice in values {
                    if choice == *value {
                        continue;
                    }
                    let label = pointer
                        .strip_prefix(scope)
                        .unwrap()
                        .trim_start_matches('/')
                        .replace(['/', '_'], "-");
                    let caption = choice
                        .as_str()
                        .map(str::to_owned)
                        .unwrap_or_else(|| choice.to_string())
                        .replace('_', "-");
                    let mut changes = vec![(pointer.clone(), choice)];
                    let gate = match (unit, key.as_str()) {
                        ("effect-auto-filter", "wave" | "rate_mode" | "note_rate") => {
                            Some("lfo_enabled")
                        }
                        (_, "highpass_slope") => Some("highpass_enabled"),
                        (_, "lowpass_slope") => Some("lowpass_enabled"),
                        (_, "drive_mode") => Some("drive_enabled"),
                        (_, "color_shape") => Some("color_enabled"),
                        ("effect-shimmer-reverb", "note") => Some("sync"),
                        _ => None,
                    };
                    if let Some(gate) = gate {
                        changes.push((format!("{path}/{gate}"), json!(true)));
                    }
                    if key == "note_rate" && fields.contains_key("rate_mode") {
                        changes.push((format!("{path}/rate_mode"), json!(LfoRateMode::Note)));
                    }
                    variants.push((format!("{label}-{caption}"), changes));
                }
                collect_variants(unit, value, scope, &pointer, variants);
            }
        }
        Value::Array(values) => {
            // Controls for repeated bands, voices and slots use the same editor.
            if let Some(first) = values.first() {
                collect_variants(unit, first, scope, &format!("{path}/0"), variants);
            }
        }
        _ => {}
    }
}

fn choices(unit: &str, key: &str, path: &str) -> Vec<Value> {
    fn values<T: Serialize>(items: &[T]) -> Vec<Value> {
        items
            .iter()
            .map(|item| serde_json::to_value(item).unwrap())
            .collect()
    }

    match (unit, key) {
        ("effect-filter" | "effect-auto-filter", "shape") => values(FilterShape::ALL),
        ("effect-drive", "color_shape") => values(&DriveV2ColorShape::ALL),
        ("effect-drive", "clip") => values(&DriveV2Clip::ALL),
        ("effect-multiband-equalizer", "mode") => values(&EqBandMode::ALL),
        ("effect-limiter", "mode") => values(&[LimiterMode::Peak, LimiterMode::TruePeak]),
        ("effect-limiter", "routing") => {
            values(&[LimiterRouting::LeftRight, LimiterRouting::MidSide])
        }
        ("effect-direction-mixer", "input") => {
            values(&[DirectionMixerInput::LeftRight, DirectionMixerInput::MidSide])
        }
        ("effect-harmonic-lift", "quality") => {
            values(&[HarmonicQuality::Normal, HarmonicQuality::Hq])
        }
        ("effect-saturator", "shape") => values(&SaturatorShape::ALL),
        ("effect-saturator", "clip_mode") => values(&SaturatorClipMode::ALL),
        ("effect-transient-shaper", "clip_mode") => values(&TransientShaperClipMode::ALL),
        ("effect-exciter", "mode") => values(&ExciterMode::ALL),
        ("effect-exciter", "shape") => values(&ExciterShape::ALL),
        ("effect-plate-reverb", "drive_mode") => values(&PlateDriveMode::ALL),
        (_, "highpass_slope" | "lowpass_slope") => values(&ReverbFilterSlope::ALL),
        (_, "detection") => values(&[CompressorDetection::Peak, CompressorDetection::Rms]),
        (_, "wave") => values(LfoWave::ALL),
        (_, "rate_mode") => values(LfoRateMode::ALL),
        (_, "note_rate") => values(&[0, 13, 14, NoteRate::COUNT - 1]),
        ("effect-loudness", "target") => values(&[0, 1, 2]),
        ("effect-chorus", "voices") => values(&[1, 2, 3, 4]),
        ("effect-stereo-spread", "order") => values(&[2, 6, 12]),
        ("effect-bitcrusher", "resolution_bits") => values(&[4, 8, 16]),
        ("effect-bitcrusher", "downsampling") => values(&[1, 4, 8]),
        ("effect-shimmer-reverb", "note") => values(&[0, 4, 15]),
        ("effect-shimmer-reverb", "pitch_1" | "pitch_2") => values(&[-12, 0, 12]),
        ("component-oscillator", "waveform") => values(&Waveform::ALL),
        ("component-oscillator", "unison") => values(&OscillatorUnison::ALL),
        ("component-oscillator", "glide_time_ms") => values(&[180]),
        ("component-lfo", "restart") => values(&LfoRestart::ALL),
        ("component-lfo", "polarity") => values(&[LfoPolarity::Unipolar, LfoPolarity::Bipolar]),
        ("component-envelope", "mode") => values(&EnvelopeMode::ALL),
        (_, "timing") => values(&EnvelopeTiming::ALL),
        (_, "shape")
            if path.contains("/attack/")
                || path.contains("/decay/")
                || path.contains("/release/") =>
        {
            values(&CurveShape::ALL)
        }
        ("component-sampler" | "component-granulizer", "trigger") => {
            values(&[SamplerTrigger::OneShot, SamplerTrigger::Gate])
        }
        ("component-sampler", "mode") => {
            values(&[SamplerMode::Off, SamplerMode::Time, SamplerMode::Bars])
        }
        ("component-granulizer", "window") => values(&GrainWindow::ALL),
        ("component-noise", "kind") => values(&NoiseType::ALL),
        _ => Vec::new(),
    }
}

#[test]
fn workflow_unit_projects_validate() {
    let root = std::env::temp_dir().join(format!("sounddesk-unit-fixtures-{}", Id::new_v4()));
    fs::create_dir(&root).unwrap();
    let fixtures = make_fixtures(&root);
    let mut images = std::collections::HashSet::new();
    for fixture in fixtures {
        assert!(fixture.cases.len() > 1, "{}", fixture.unit);
        assert!(
            fixture
                .cases
                .iter()
                .all(|case| images.insert(case.image.clone()))
        );
        // The manifest must also load its media and sampler preparations.
        daw_project::Session::open(&root.join(fixture.unit)).unwrap();
    }
    fs::remove_dir_all(root).unwrap();
}
