use daw_core::{ClipLoop, DEFAULT_TRACK_COLOR, Edit, Project, RgbColor, default_track_color};
use daw_project::Session;
use std::{fs, path::PathBuf};

#[path = "support/fixture_dir.rs"]
mod fixture_dir;
use fixture_dir::FixtureDir;

struct Fixture(FixtureDir);
impl Fixture {
    fn new() -> Self {
        let p = FixtureDir::new("daw-test");
        Self(p)
    }
    fn wav(&self, name: &str, rate: u32, channels: u16, bits: u16, float: bool) -> PathBuf {
        let path = self.0.join(name);
        let mut writer = hound::WavWriter::create(
            &path,
            hound::WavSpec {
                channels,
                sample_rate: rate,
                bits_per_sample: bits,
                sample_format: if float {
                    hound::SampleFormat::Float
                } else {
                    hound::SampleFormat::Int
                },
            },
        )
        .unwrap();
        for i in 0..rate / 10 {
            for _ in 0..channels {
                let s = (i as f32 * 440.0 * std::f32::consts::TAU / rate as f32).sin() * 0.25;
                if float {
                    writer.write_sample(s).unwrap();
                } else if bits == 16 {
                    writer.write_sample((s * 32767.0) as i16).unwrap();
                } else {
                    writer.write_sample((s * 8388607.0) as i32).unwrap();
                }
            }
        }
        writer.finalize().unwrap();
        path
    }
}

#[test]
fn reversed_trimmed_stretch_reuses_prepared_audio_and_exports_after_reopen() {
    use daw_media::{ExportSettings, WavCodec};
    let fixture = Fixture::new();
    let source = fixture.wav("reverse.wav", 48_000, 2, 32, true);
    let bytes = fs::read(&source).unwrap();
    let mut session = Session::default();
    let id = session.import(&source, None, 2_000).unwrap();
    let clip = &mut session.project.tracks[0].clips[0];
    clip.stretch = daw_core::ClipStretch::new(2, 3);
    clip.source_offset_frame = 900;
    clip.length_frames = 4_000;
    session.prepare_stretches().unwrap();
    let renderer = |session: &Session| {
        let mut renderer = daw_engine::Renderer::try_new(session.plan()).unwrap();
        let mut samples = vec![[0.; 2]; 4_000];
        renderer.render_offline_at(2_000, &mut samples);
        samples
    };
    let mut expected = renderer(&session);
    expected.reverse();
    let original = session.project.clone();
    session.project.edit(Edit::ReverseClip(id)).unwrap();
    assert!(!session.audio_preparation_needed(&session.project));
    assert_eq!(renderer(&session), expected);

    let folder = fixture.0.join("reversed");
    session.save(&folder).unwrap();
    let loaded = Session::open(&folder).unwrap();
    assert_eq!(loaded.project.tracks, session.project.tracks);
    let output = fixture.0.join("rendered.wav");
    loaded
        .export_with_settings(
            &output,
            false,
            ExportSettings {
                wav_codec: WavCodec::Float32,
                ..Default::default()
            },
        )
        .unwrap();
    let actual = daw_media::decode_wav(&output).unwrap();
    assert_eq!(&actual.samples[2_000..6_000], expected);
    assert_eq!(fs::read(source).unwrap(), bytes);

    let (split, _) = loaded
        .project
        .split_clips(&[id], 3_500, Default::default())
        .unwrap();
    let before = &loaded.project.tracks[0].clips[0];
    for clip in &split.tracks[0].clips {
        for local in 0..clip.length_frames {
            assert_eq!(
                clip.source_frame(local),
                before.source_frame(clip.start_frame - before.start_frame + local),
            );
        }
    }
    assert_eq!(
        loaded.project.edited(Edit::ReverseClip(id)).unwrap().tracks,
        original.tracks
    );
}

#[test]
fn included_storage_roundtrips_save_save_as_and_session_open() {
    let fixture = Fixture::new();
    let source = fixture.wav("original.wav", 48_000, 2, 24, false);
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let folder = fixture.0.join("project");
    session.save(&folder).unwrap();
    let before = fs::read(folder.join("project.json")).unwrap();
    let relative = "assets/sources/included.wav";
    fs::create_dir_all(folder.join("assets/sources")).unwrap();
    fs::copy(&source, folder.join(relative)).unwrap();
    session.project.assets[0].source.storage = Some(daw_core::SourceStorage::Project);
    session.project.assets[0].source.path_kind = "relative".into();
    session.project.assets[0].source.path = relative.into();
    session.project.validate().unwrap();
    let wire = serde_json::to_vec(&session.project).unwrap();
    let round_trip: Project = serde_json::from_slice(&wire).unwrap();
    assert_eq!(round_trip, session.project);
    assert_eq!(
        session.source_path(&round_trip.assets[0]).unwrap(),
        fs::canonicalize(folder.join(relative)).unwrap()
    );
    session.save(&folder).unwrap();
    assert_ne!(fs::read(folder.join("project.json")).unwrap(), before);
    let destination = fixture.0.join("copy");
    session.save(&destination).unwrap();
    fs::remove_file(&source).unwrap();
    fs::remove_dir_all(&folder).unwrap();
    let reopened = Session::open(&destination).unwrap();
    assert!(reopened.warnings.is_empty());
    assert!(reopened.project.assets[0].source.is_included_recording());
    assert_eq!(
        reopened.audio[&reopened.project.assets[0].id].samples,
        session.audio[&session.project.assets[0].id].samples
    );
}

#[test]
fn included_manifest_escapes_are_rejected_before_session_preparation() {
    let fixture = Fixture::new();
    let source = fixture.wav("original.wav", 48_000, 1, 16, false);
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let folder = fixture.0.join("project");
    session.save(&folder).unwrap();
    let mut manifest = serde_json::to_value(&session.project).unwrap();
    manifest["assets"][0]["source"]["storage"] = serde_json::json!("project");
    manifest["assets"][0]["source"]["path_kind"] = serde_json::json!("relative");
    for path in [
        "../original.wav",
        "assets/sources/../original.wav",
        "assets/sources/CON.wav",
    ] {
        manifest["assets"][0]["source"]["path"] = serde_json::json!(path);
        let bytes = serde_json::to_vec(&manifest).unwrap();
        fs::write(folder.join("project.json"), &bytes).unwrap();
        assert!(daw_project::inspect_project(&folder).is_err());
        assert!(
            Session::open(&folder)
                .err()
                .unwrap()
                .0
                .contains("Included recordings require")
        );
        assert_eq!(fs::read(folder.join("project.json")).unwrap(), bytes);
    }
}

#[test]
fn processing_rate_and_buffer_survive_save_reopen_import_stretch_and_render() {
    let f = Fixture::new();
    let source = f.wav("high-rate.wav", 96_000, 2, 24, false);
    let source_bytes = fs::read(&source).unwrap();
    let mut session = Session::default();
    session.import(&source, None, 48_000).unwrap();
    let clip = &mut session.project.tracks[0].clips[0];
    clip.source_offset_frame = 240;
    clip.length_frames = 2400;
    clip.repeat = Some(ClipLoop {
        length_frames: 960,
        phase_frame: 240,
    });
    clip.stretch = daw_core::ClipStretch::new(2, 3);
    session.prepare_stretches().unwrap();
    let clip = session.project.tracks[0].clips[0].clone();
    let before = session.project.clone();
    let mut changed = session.with_audio_settings(96_000, 128).unwrap();
    let audio = &changed.audio[&clip.asset_id];
    assert_eq!(audio.sample_rate_hz, 96_000);
    assert_eq!(audio.samples.len(), 9600);
    assert_eq!(
        *audio.samples,
        *daw_media::decode_wav_at_rate(&source, 96_000)
            .unwrap()
            .samples
    );
    assert_eq!(
        changed.stretched_audio[&daw_media::ClipAudioKey::for_clip(&clip).unwrap()]
            .samples
            .len(),
        14_400
    );
    let next_clip = &changed.project.tracks[0].clips[0];
    assert_eq!(next_clip.start_frame, clip.start_frame * 2);
    assert_eq!(next_clip.source_offset_frame, clip.source_offset_frame * 2);
    assert_eq!(next_clip.length_frames, clip.length_frames * 2);
    assert_eq!(
        next_clip.repeat.unwrap().phase_frame,
        clip.repeat.unwrap().phase_frame * 2
    );
    assert_eq!(next_clip.stretch, clip.stretch);
    assert_eq!(
        changed.project.assets[0].source_metadata.sample_rate_hz,
        96_000
    );
    changed.save(&f.0.join("project")).unwrap();
    let loaded = Session::open(&f.0.join("project")).unwrap();
    assert_eq!(loaded.project.sample_rate_hz, 96_000);
    assert_eq!(loaded.project.buffer_size_frames, 128);
    assert_eq!(loaded.audio[&clip.asset_id].sample_rate_hz, 96_000);
    assert_eq!(
        loaded.stretched_audio[&daw_media::ClipAudioKey::for_clip(&clip).unwrap()].sample_rate_hz,
        96_000
    );
    let output = f.0.join("high-rate-mix.wav");
    loaded.export(&output, false).unwrap();
    let reader = hound::WavReader::open(&output).unwrap();
    assert_eq!(reader.spec().sample_rate, 96_000);
    assert_eq!(u64::from(reader.duration()), loaded.project.end());
    let mut imported = loaded.clone();
    imported
        .import(&source, None, imported.project.frames(2.0))
        .unwrap();
    assert_eq!(
        imported.project.assets.last().unwrap().decoded_frame_count,
        9600
    );
    assert_eq!(fs::read(&source).unwrap(), source_bytes);
    assert_eq!(format!("{:?}", session.project), format!("{before:?}"));
}

#[test]
fn legacy_projects_default_buffer_and_failed_audio_changes_retain_session() {
    let f = Fixture::new();
    let mut json = serde_json::to_value(Project::default()).unwrap();
    json.as_object_mut().unwrap().remove("buffer_size_frames");
    fs::write(f.0.join("project.json"), serde_json::to_vec(&json).unwrap()).unwrap();
    let legacy = Session::open(&f.0).unwrap();
    assert_eq!(legacy.project.sample_rate_hz, 48_000);
    assert_eq!(legacy.project.buffer_size_frames, 512);
    let source = f.wav("source.wav", 48_000, 2, 16, false);
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let before = format!("{:?}", session.project);
    let asset = session.project.assets[0].id;
    let samples = session.audio[&asset].samples.clone();
    fs::write(&source, b"broken").unwrap();
    assert!(session.with_audio_settings(44_100, 256).is_err());
    assert_eq!(format!("{:?}", session.project), before);
    assert!(std::sync::Arc::ptr_eq(
        &samples,
        &session.audio[&asset].samples
    ));
    let buffer_only = session.with_audio_settings(48_000, 64).unwrap();
    assert_eq!(buffer_only.project.buffer_size_frames, 64);
    assert!(std::sync::Arc::ptr_eq(
        &samples,
        &buffer_only.audio[&asset].samples
    ));
    fs::remove_file(source).unwrap();
    let cached = session.with_audio_settings(44_100, 256).unwrap();
    assert_eq!(cached.audio[&asset].samples.len(), 4410);
    assert!(cached.warnings.last().unwrap().contains("cached audio"));
}

#[test]
fn resize_neighbor_trims_preserve_source_audio_and_survive_save_render_and_reopen() {
    use daw_core::{Clip, ClipEdge, Id};
    let fixture = Fixture::new();
    let source = fixture.wav("source.wav", 48000, 2, 16, false);
    let source_bytes = fs::read(&source).unwrap();
    let mut session = Session::default();
    session.import(&source, None, 400).unwrap();
    let primary = &mut session.project.tracks[0].clips[0];
    primary.length_frames = 600;
    let primary = primary.clone();
    let covered = Clip {
        id: Id::new_v4(),
        start_frame: 1050,
        length_frames: 200,
        source_offset_frame: 600,
        ..primary.clone()
    };
    let neighbor = Clip {
        id: Id::new_v4(),
        start_frame: 1400,
        length_frames: 600,
        source_offset_frame: 1200,
        repeat: Some(ClipLoop {
            length_frames: 100,
            phase_frame: 25,
        }),
        ..primary.clone()
    };
    session.project.tracks[0]
        .clips
        .extend([covered.clone(), neighbor.clone()]);
    session.project.validate().unwrap();
    let samples = session.audio[&primary.asset_id].samples.clone();
    session
        .project
        .edit(Edit::ResizeClips {
            clips: vec![primary.looped_by(ClipEdge::Right, 700)],
            edge: ClipEdge::Right,
        })
        .unwrap();
    assert_eq!(session.project.tracks[0].clips.len(), 2);
    let remaining = session.project.tracks[0]
        .clips
        .iter()
        .find(|clip| clip.id == neighbor.id)
        .unwrap();
    assert_eq!(
        (remaining.start_frame, remaining.length_frames),
        (1700, 300)
    );
    for local in 0..300 {
        assert_eq!(
            remaining.source_frame(local),
            neighbor.source_frame(local + 300)
        );
    }
    assert!(std::sync::Arc::ptr_eq(
        &samples,
        &session.audio[&primary.asset_id].samples
    ));
    let mut before = vec![[0.0; 2]; session.project.end() as usize];
    session.plan().render(0, &mut before);
    session.save(&fixture.0.join("project")).unwrap();
    session
        .export(&fixture.0.join("before.wav"), false)
        .unwrap();
    let reopened = Session::open(&fixture.0.join("project")).unwrap();
    let mut after = vec![[0.0; 2]; before.len()];
    reopened.plan().render(0, &mut after);
    assert_eq!(before, after);
    let remaining = reopened.project.tracks[0]
        .clips
        .iter()
        .find(|clip| clip.id == neighbor.id)
        .unwrap();
    assert_eq!(remaining.repeat.unwrap().phase_frame, 25);
    assert!(
        !reopened.project.tracks[0]
            .clips
            .iter()
            .any(|clip| clip.id == covered.id)
    );
    reopened
        .export(&fixture.0.join("after.wav"), false)
        .unwrap();
    assert_eq!(
        fs::read(fixture.0.join("before.wav")).unwrap(),
        fs::read(fixture.0.join("after.wav")).unwrap()
    );
    assert_eq!(fs::read(source).unwrap(), source_bytes);
}

#[test]
fn named_project_save_and_save_as_create_child_folders_and_keep_sources() {
    let fixture = Fixture::new();
    let source = fixture.wav("source.wav", 48000, 2, 16, false);
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let id = session.project.project_id;
    let asset = session.project.assets[0].id;
    let samples = session.audio[&asset].samples.clone();
    session.save_new(&fixture.0, "  First mix  ").unwrap();
    let first = fixture.0.join("First mix");
    assert_eq!(session.folder, Some(first.clone()));
    assert_eq!(session.project.name, "First mix");
    assert!(first.join("assets").is_dir());
    assert!(!fixture.0.join("project.json").exists());
    let manifest = fs::read(first.join("project.json")).unwrap();
    session.export(&fixture.0.join("first.wav"), false).unwrap();
    let parent = fixture.0.join("another location");
    fs::create_dir(&parent).unwrap();
    session.save_new(&parent, "Second mix").unwrap();
    let second = parent.join("Second mix");
    assert_eq!(session.folder, Some(second.clone()));
    assert_eq!(session.project.name, "Second mix");
    assert_eq!(session.project.project_id, id);
    assert!(std::sync::Arc::ptr_eq(
        &samples,
        &session.audio[&asset].samples
    ));
    assert_eq!(fs::read(first.join("project.json")).unwrap(), manifest);
    let reopened = Session::open(&second).unwrap();
    assert!(reopened.warnings.is_empty());
    assert_eq!(reopened.project.name, "Second mix");
    assert_eq!(reopened.project.project_id, id);
    assert_eq!(reopened.audio[&asset].samples, samples);
    assert_eq!(
        session.source_path(&session.project.assets[0]).unwrap(),
        source
    );
    reopened
        .export(&fixture.0.join("second.wav"), false)
        .unwrap();
    assert_eq!(
        fs::read(fixture.0.join("first.wav")).unwrap(),
        fs::read(fixture.0.join("second.wav")).unwrap()
    );
    session.save(&second).unwrap();
    assert!(!second.join("Second mix").exists());
    assert_eq!(Session::open(&first).unwrap().project.name, "First mix");
}

#[test]
fn named_saves_reject_invalid_names_collisions_and_fail_without_changing_session() {
    use daw_project::project_folder_name;
    let fixture = Fixture::new();
    for name in [
        "",
        "  ",
        ".",
        "..",
        "../escape",
        "a/b",
        "a\\b",
        "a:b",
        "bad\nname",
        "a?b",
        "a*b",
        "a\"b",
        "a<b",
        "a>b",
        "a|b",
        "name.",
        "CON",
        "nul.wav",
        "COM1",
        "lpt9.txt",
    ] {
        assert!(project_folder_name(name).is_err(), "Accepted {name:?}");
        assert!(Session::default().save_new(&fixture.0, name).is_err());
    }
    assert!(project_folder_name(&"a".repeat(256)).is_err());
    assert_eq!(project_folder_name("  Música 01  ").unwrap(), "Música 01");
    assert_eq!(
        project_folder_name("Composition 1").unwrap(),
        "Composition 1"
    );
    assert!(fs::read_dir(&fixture.0).unwrap().next().is_none());
    let source = fixture.wav("source.wav", 48000, 2, 16, false);
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    session.save_new(&fixture.0, "Existing").unwrap();
    let before = serde_json::to_value(&session.project).unwrap();
    let folder = session.folder.clone();
    let manifest = fs::read(fixture.0.join("Existing/project.json")).unwrap();
    assert!(
        session
            .save_new(&fixture.0, "Existing")
            .unwrap_err()
            .to_string()
            .contains("already exists")
    );
    assert_eq!(
        fs::read(fixture.0.join("Existing/project.json")).unwrap(),
        manifest
    );
    fs::write(fixture.0.join("occupied"), b"leave this file").unwrap();
    assert!(session.save_new(&fixture.0, "occupied").is_err());
    assert_eq!(
        fs::read(fixture.0.join("occupied")).unwrap(),
        b"leave this file"
    );
    assert!(session.save_new(&fixture.0.join("absent"), "New").is_err());
    assert!(!fixture.0.join("absent").exists());
    assert!(session.save_new(&source, "New").is_err());
    assert_eq!(session.folder, folder);
    assert_eq!(serde_json::to_value(&session.project).unwrap(), before);
    let mut invalid_source = session.clone();
    invalid_source.folder = None;
    invalid_source.project.assets[0].source.path = "source.wav".into();
    invalid_source.project.assets[0].source.path_kind = "relative".into();
    let before = serde_json::to_value(&invalid_source.project).unwrap();
    assert!(invalid_source.save_new(&fixture.0, "Failed save").is_err());
    assert!(!fixture.0.join("Failed save").exists());
    assert!(invalid_source.folder.is_none());
    assert_eq!(
        serde_json::to_value(&invalid_source.project).unwrap(),
        before
    );
}

#[test]
fn failed_generated_save_as_releases_the_name_and_allows_retry() {
    let fixture = Fixture::new();
    let generated = fixture.0.join("generated");
    fs::create_dir(&generated).unwrap();
    let media = Fixture(FixtureDir::adopt(generated));
    let first = media.wav("first.wav", 48000, 2, 16, false);
    let second = media.wav("second.wav", 48000, 2, 16, false);
    let mut session = Session::default();
    session.import(&first, None, 0).unwrap();
    session.import(&second, None, 0).unwrap();
    for asset in &mut session.project.assets {
        asset.source.kind = "generated".into();
    }
    session.save_new(&fixture.0, "Original").unwrap();
    let original = session.folder.clone().unwrap();
    let manifest = fs::read(original.join("project.json")).unwrap();
    let before = session.project.clone();
    let copied_first = session.source_path(&session.project.assets[0]).unwrap();
    let missing = session.source_path(&session.project.assets[1]).unwrap();
    let missing_bytes = fs::read(&missing).unwrap();
    fs::remove_file(&missing).unwrap();
    let sibling = fixture.0.join("keep.txt");
    fs::write(&sibling, b"unrelated contents").unwrap();

    assert!(session.save_new(&fixture.0, "Retry").is_err());
    assert_eq!(session.project, before);
    assert_eq!(session.folder.as_ref(), Some(&original));
    assert_eq!(fs::read(original.join("project.json")).unwrap(), manifest);
    assert!(copied_first.is_file());
    assert_eq!(fs::read(&sibling).unwrap(), b"unrelated contents");
    assert!(!fixture.0.join("Retry").exists());

    fs::write(&missing, missing_bytes).unwrap();
    session.save_new(&fixture.0, "Retry").unwrap();
    let destination = fixture.0.join("Retry");
    assert_eq!(session.folder.as_ref(), Some(&destination));
    let reopened = Session::open(&destination).unwrap();
    assert!(reopened.warnings.is_empty(), "{:?}", reopened.warnings);
    for asset in &reopened.project.assets {
        let path = reopened.source_path(asset).unwrap();
        assert!(path.starts_with(destination.join("stems")));
        assert!(path.is_file());
        assert_eq!(
            reopened.audio[&asset.id].samples,
            session.audio[&asset.id].samples
        );
    }
    assert_eq!(fs::read(original.join("project.json")).unwrap(), manifest);
    assert_eq!(fs::read(&sibling).unwrap(), b"unrelated contents");
}

#[test]
fn export_progress_tracks_encoded_frames_without_changing_audio() {
    use daw_media::{ExportFormat, ExportSettings};
    let fixture = Fixture::new();
    let source = fixture.wav("progress-source.wav", 48000, 2, 16, false);
    let mut session = Session::default();
    session.import(&source, None, 2400).unwrap();
    for format in ExportFormat::ALL {
        let settings = ExportSettings {
            format,
            ..Default::default()
        };
        let output = fixture.0.join(format!("progress.{}", format.extension()));
        let mut events = Vec::new();
        let warnings = session
            .export_with_progress(&output, false, settings, |frames, total| {
                events.push((frames, total))
            })
            .unwrap();
        assert!(warnings.is_empty());
        let total = session.project.end();
        assert_eq!(events.first(), Some(&(0, total)));
        assert_eq!(events.last(), Some(&(total, total)));
        assert!(
            events
                .windows(2)
                .all(|pair| pair[1].0 > pair[0].0 && pair[1].0 - pair[0].0 <= 1024)
        );
        assert!(
            events
                .iter()
                .all(|&(frames, end)| frames <= total && end == total)
        );
        let plain = fixture.0.join(format!("plain.{}", format.extension()));
        session
            .export_with_settings(&plain, false, settings)
            .unwrap();
        assert_eq!(fs::read(output).unwrap(), fs::read(plain).unwrap());
    }
}

#[test]
fn export_region_appends_only_the_tail_of_audio_before_its_end() {
    use daw_media::{ExportSettings, WavCodec};
    use daw_project::ExportRegion;
    let fixture = Fixture::new();
    let source = fixture.wav("range-source.wav", 48_000, 2, 32, true);
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    session.project.tracks[0]
        .effects
        .push(daw_core::EffectInstance::plate_reverb());
    let region = ExportRegion {
        start_frame: 1000,
        end_frame: 4000,
        include_tail: true,
    };
    let mut cutoff = session.clone();
    cutoff.project.tracks[0].clips[0].length_frames = region.end_frame;
    session.import(&source, None, 4800).unwrap();
    let settings = ExportSettings {
        wav_codec: WavCodec::Float32,
        ..Default::default()
    };
    let tail = fixture.0.join("with-tail.wav");
    let reference = fixture.0.join("tail-reference.wav");
    let mut total = 0;
    session
        .export_region_with_progress(&tail, false, settings, region, |_, frames| total = frames)
        .unwrap();
    cutoff
        .export_region_with_progress(&reference, false, settings, region, |_, _| {})
        .unwrap();
    assert!(total > region.end_frame - region.start_frame);
    assert_eq!(fs::read(tail).unwrap(), fs::read(reference).unwrap());

    let dry = fixture.0.join("no-tail.wav");
    let region = ExportRegion {
        include_tail: false,
        ..region
    };
    session
        .export_region_with_progress(&dry, false, settings, region, |_, _| {})
        .unwrap();
    assert_eq!(hound::WavReader::open(&dry).unwrap().duration(), 3000);
    session
        .export_range(&fixture.0.join("cli-range.wav"), settings, 1000..4000)
        .unwrap();
    assert_eq!(
        fs::read(dry).unwrap(),
        fs::read(fixture.0.join("cli-range.wav")).unwrap()
    );
}

#[test]
fn midi_clip_release_matches_playback_in_export_ranges_and_include_tail() {
    use daw_media::{ExportSettings, WavCodec};
    use daw_project::ExportRegion;
    const END: u64 = 12_000;
    const RELEASE: u64 = 9_600;
    let fixture = Fixture::new();
    let mut session = Session::default();
    let track = session.project.add_midi_track().unwrap();
    let clip_id = session.project.add_midi_pattern(track, 0).unwrap();
    session
        .project
        .edit(daw_core::Edit::ReplaceMidiPattern {
            clip_id,
            pattern: daw_core::MidiPattern {
                length_ticks: 3840,
                notes: vec![daw_core::MidiNote {
                    id: daw_core::Id::new_v4(),
                    start_tick: 0,
                    length_ticks: 960,
                    pitch: 69,
                    velocity: 127,
                }],
            },
        })
        .unwrap();
    session.project.tracks[0].clips[0].length_frames = END;
    let layer = &mut session
        .project
        .instrument_settings_mut(track)
        .unwrap()
        .layers[0];
    layer.amplitude.install(true);
    let contour = layer.amplitude.contour.as_mut().unwrap();
    contour.release.time_ms = 200.0;
    contour.release.shape = daw_core::CurveShape::Linear;
    let mut renderer = daw_engine::Renderer::new(session.plan());
    renderer.play();
    let playback: Vec<_> = (0..END + RELEASE)
        .flat_map(|_| renderer.next_sample())
        .collect();
    assert!(
        playback[END as usize * 2..]
            .iter()
            .any(|sample| sample.abs() > 0.03)
    );
    let settings = ExportSettings {
        wav_codec: WavCodec::Float32,
        ..Default::default()
    };
    for (name, end_frame, include_tail) in
        [("exact.wav", END + 1200, false), ("tail.wav", END, true)]
    {
        let path = fixture.0.join(name);
        let start_frame = END - 1200;
        session
            .export_region_with_progress(
                &path,
                false,
                settings,
                ExportRegion {
                    start_frame,
                    end_frame,
                    include_tail,
                },
                |_, _| {},
            )
            .unwrap();
        let output = hound::WavReader::open(path)
            .unwrap()
            .samples::<f32>()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        let expected_end = if include_tail {
            END + RELEASE
        } else {
            end_frame
        };
        assert_eq!(
            output,
            playback[start_frame as usize * 2..expected_end as usize * 2]
        );
    }
}

#[test]
fn export_formats_write_selected_codecs_and_mp3_preserves_gapless_length() {
    use daw_media::{ExportFormat, ExportSettings, Mp3Bitrate, WavCodec};
    use symphonia::core::{
        audio::SampleBuffer, codecs::DecoderOptions, formats::FormatOptions, io::MediaSourceStream,
        meta::MetadataOptions, probe::Hint,
    };
    let fixture = Fixture::new();
    let source = fixture.wav("formats.wav", 48000, 2, 16, false);
    let mut session = Session::default();
    session.import(&source, None, 2400).unwrap();
    session.project.tracks[0].pan = -0.4;
    let clip = &mut session.project.tracks[0].clips[0];
    clip.length_frames = 48001;
    clip.repeat = Some(ClipLoop {
        length_frames: 4800,
        phase_frame: 0,
    });
    session.project.transport.r#loop = daw_core::Loop {
        enabled: true,
        start_frame: 2400,
        end_frame: 7200,
    };
    let before = serde_json::to_value(&session.project).unwrap();
    let mut rendered = vec![[0.0; 2]; session.project.end() as usize];
    session.plan().render(0, &mut rendered);
    for codec in WavCodec::ALL {
        let settings = ExportSettings {
            wav_codec: codec,
            ..Default::default()
        };
        let output = fixture.0.join(format!("{codec:?}.wav"));
        session
            .export_with_settings(&output, false, settings)
            .unwrap();
        let reader = hound::WavReader::open(&output).unwrap();
        assert_eq!(reader.spec().channels, 2);
        assert_eq!(reader.spec().sample_rate, 48000);
        assert_eq!(reader.duration(), rendered.len() as u32);
        let (bits, sample_format) = match codec {
            WavCodec::Pcm16 => (16, hound::SampleFormat::Int),
            WavCodec::Pcm24 => (24, hound::SampleFormat::Int),
            WavCodec::Float32 => (32, hound::SampleFormat::Float),
        };
        assert_eq!(reader.spec().bits_per_sample, bits);
        assert_eq!(reader.spec().sample_format, sample_format);
        let decoded = daw_media::decode_wav(&output).unwrap();
        let tolerance = if codec == WavCodec::Pcm16 {
            2.0 / 32768.0
        } else if codec == WavCodec::Pcm24 {
            2.0 / 8_388_608.0
        } else {
            0.0
        };
        for (actual, expected) in decoded.samples.iter().zip(&rendered) {
            for ch in 0..2 {
                assert!((actual[ch] - expected[ch]).abs() <= tolerance);
            }
        }
        let again = fixture.0.join(format!("{codec:?}-again.wav"));
        session
            .export_with_settings(&again, false, settings)
            .unwrap();
        assert_eq!(fs::read(&output).unwrap(), fs::read(again).unwrap());
        if codec == WavCodec::Pcm24 {
            let default = fixture.0.join("default.wav");
            session.export(&default, false).unwrap();
            assert_eq!(fs::read(default).unwrap(), fs::read(output).unwrap());
        }
    }
    for bitrate in Mp3Bitrate::ALL {
        let output = fixture.0.join(format!("{}.mp3", bitrate.kbps()));
        let settings = ExportSettings {
            format: ExportFormat::Mp3,
            mp3_bitrate: bitrate,
            ..Default::default()
        };
        session
            .export_with_settings(&output, false, settings)
            .unwrap();
        let bytes = fs::read(&output).unwrap();
        assert_eq!(bytes[0], 0xff);
        assert_eq!(bytes[1] & 0xfe, 0xfa); // MPEG-1, Layer III.
        assert_eq!(bytes[2] & 0x0c, 0x04); // 48 kHz.
        let bitrate_table = [
            0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0,
        ];
        assert_eq!(bitrate_table[(bytes[2] >> 4) as usize], bitrate.kbps());
        let mss = MediaSourceStream::new(
            Box::new(fs::File::open(&output).unwrap()),
            Default::default(),
        );
        let mut hint = Hint::new();
        hint.with_extension("mp3");
        let mut format = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions {
                    enable_gapless: true,
                    ..Default::default()
                },
                &MetadataOptions::default(),
            )
            .unwrap()
            .format;
        let track = format.default_track().unwrap();
        assert_eq!(track.codec_params.sample_rate, Some(48000));
        assert_eq!(track.codec_params.channels.unwrap().count(), 2);
        let mut decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())
            .unwrap();
        let mut samples = Vec::new();
        loop {
            let packet = match format.next_packet() {
                Ok(packet) => packet,
                Err(symphonia::core::errors::Error::IoError(error))
                    if error.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    break;
                }
                Err(error) => panic!("{error}"),
            };
            let decoded = decoder.decode(&packet).unwrap();
            let mut buffer = SampleBuffer::<f32>::new(decoded.capacity() as u64, *decoded.spec());
            buffer.copy_interleaved_ref(decoded);
            samples.extend_from_slice(buffer.samples());
        }
        assert_eq!(
            samples.len(),
            rendered.len() * 2,
            "{} kbps gapless duration",
            bitrate.kbps()
        );
        let mse: f64 = samples
            .iter()
            .zip(rendered.iter().flatten())
            .map(|(a, b)| f64::from(a - b).powi(2))
            .sum::<f64>()
            / samples.len() as f64;
        assert!(
            mse.sqrt() < 0.015,
            "{} kbps RMS error {}",
            bitrate.kbps(),
            mse.sqrt()
        );
        assert!(samples[..4000].iter().all(|sample| sample.abs() < 0.002));
        let again = fixture.0.join("repeat.mp3");
        session
            .export_with_settings(&again, true, settings)
            .unwrap();
        assert_eq!(bytes, fs::read(again).unwrap());
    }
    assert_eq!(serde_json::to_value(&session.project).unwrap(), before);
}

#[test]
fn export_settings_keep_overwrite_protection_and_float_headroom() {
    use daw_media::{ExportFormat, ExportSettings, WavCodec};
    let fixture = Fixture::new();
    let source = fixture.wav("source.wav", 48000, 2, 16, false);
    let source_bytes = fs::read(&source).unwrap();
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    session.project.master.gain_db = 24.0;
    let project_folder = fixture.0.join("project");
    session.save(&project_folder).unwrap();
    // Save can add platform-specific durability notices. Exercise inherited
    // notices on every platform, including hosts where directory sync succeeds.
    session.warnings.push("Existing session notice".into());
    let manifest = fs::read(project_folder.join("project.json")).unwrap();
    for settings in [
        ExportSettings::default(),
        ExportSettings {
            wav_codec: WavCodec::Pcm16,
            ..Default::default()
        },
        ExportSettings {
            wav_codec: WavCodec::Float32,
            ..Default::default()
        },
        ExportSettings {
            format: ExportFormat::Mp3,
            ..Default::default()
        },
    ] {
        let output = fixture.0.join(format!(
            "{:?}.{}",
            settings.wav_codec,
            settings.format.extension()
        ));
        fs::write(&output, b"existing output").unwrap();
        assert!(
            session
                .export_with_settings(&output, false, settings)
                .is_err()
        );
        assert_eq!(fs::read(&output).unwrap(), b"existing output");
        assert!(
            session
                .export_with_settings(&source, true, settings)
                .is_err()
        );
        assert!(
            session
                .export_with_settings(&project_folder.join("project.json"), true, settings)
                .is_err()
        );
        let warnings = session
            .export_with_settings(&output, true, settings)
            .unwrap();
        if settings.format == ExportFormat::Wav && settings.wav_codec == WavCodec::Float32 {
            assert_eq!(
                warnings, session.warnings,
                "float32 export must preserve existing notices without adding a clipping warning"
            );
            assert!(
                hound::WavReader::open(&output)
                    .unwrap()
                    .samples::<f32>()
                    .any(|sample| sample.unwrap().abs() > 1.0)
            );
        } else {
            assert!(warnings.iter().any(|warning| warning.contains("clipped")));
        }
        assert!(
            Session::default()
                .export_with_settings(&output, true, settings)
                .is_err()
        );
        let completed = fs::read(&output).unwrap();
        let mut invalid_audio = session.clone();
        let audio = invalid_audio.audio.values_mut().next().unwrap();
        std::sync::Arc::make_mut(&mut audio.samples)[1000][0] = f32::NAN;
        assert!(
            invalid_audio
                .export_with_settings(&output, true, settings)
                .unwrap_err()
                .to_string()
                .contains("non-finite")
        );
        assert_eq!(fs::read(&output).unwrap(), completed);
    }
    assert_eq!(fs::read(&source).unwrap(), source_bytes);
    assert_eq!(
        fs::read(project_folder.join("project.json")).unwrap(),
        manifest
    );
    assert!(!fs::read_dir(&fixture.0).unwrap().any(|entry| {
        entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".export-")
    }));
}

#[test]
fn track_reordering_preserves_data_audio_and_saved_order() {
    let fixture = Fixture::new();
    let source = fixture.wav("reorder.wav", 48000, 2, 16, false);
    let mut session = Session::default();
    for index in 0..6 {
        session.import(&source, None, index * 4800).unwrap();
        let track = &mut session.project.tracks[index as usize];
        track.name = format!("Instrument {index}");
        track.gain_db = -(index as f32);
        track.pan = index as f32 / 10.0;
        track.muted = index == 4;
        track.soloed = index == 2;
        let clip = &mut track.clips[0];
        clip.name = format!("Take {index}");
        clip.source_offset_frame = 100;
        clip.length_frames = 3600;
        if index == 2 {
            clip.repeat = Some(ClipLoop {
                length_frames: 1200,
                phase_frame: 300,
            });
            clip.color = Some(RgbColor {
                r: 10,
                g: 90,
                b: 160,
            });
        }
    }
    let original = session.project.clone();
    let before_audio = fixture.0.join("before.wav");
    session.export(&before_audio, false).unwrap();
    let moved = original.tracks[0].id;
    session
        .project
        .edit(Edit::ReorderTrack {
            track_id: moved,
            index: 5,
        })
        .unwrap();
    let expected: Vec<_> = [1, 2, 3, 4, 5, 0]
        .map(|index| original.tracks[index].clone())
        .into();
    assert_eq!(
        serde_json::to_value(&session.project.tracks).unwrap(),
        serde_json::to_value(&expected).unwrap()
    );
    assert_eq!(
        serde_json::to_value(&session.project.assets).unwrap(),
        serde_json::to_value(&original.assets).unwrap()
    );
    let snapshot = serde_json::to_value(&session.project).unwrap();
    for invalid in [
        Edit::ReorderTrack {
            track_id: moved,
            index: 6,
        },
        Edit::ReorderTrack {
            track_id: daw_core::Id::new_v4(),
            index: 0,
        },
        Edit::Batch(vec![
            Edit::ReorderTrack {
                track_id: moved,
                index: 0,
            },
            Edit::ReorderTrack {
                track_id: moved,
                index: usize::MAX,
            },
        ]),
    ] {
        assert!(session.project.edit(invalid).is_err());
        assert_eq!(serde_json::to_value(&session.project).unwrap(), snapshot);
    }
    session
        .project
        .edit(Edit::ReorderTrack {
            track_id: moved,
            index: 5,
        })
        .unwrap();
    assert_eq!(serde_json::to_value(&session.project).unwrap(), snapshot);
    let project_folder = fixture.0.join("reordered-project");
    session.save(&project_folder).unwrap();
    let mut reopened = Session::open(&project_folder).unwrap();
    assert_eq!(
        serde_json::to_value(&reopened.project.tracks).unwrap(),
        serde_json::to_value(&expected).unwrap()
    );
    let after_audio = fixture.0.join("after.wav");
    reopened.export(&after_audio, false).unwrap();
    assert_eq!(
        fs::read(before_audio).unwrap(),
        fs::read(after_audio).unwrap()
    );
    // Move the last track back to the top, then move a middle track upward.
    reopened
        .project
        .edit(Edit::ReorderTrack {
            track_id: moved,
            index: 0,
        })
        .unwrap();
    assert_eq!(
        serde_json::to_value(&reopened.project.tracks).unwrap(),
        serde_json::to_value(&original.tracks).unwrap()
    );
    reopened
        .project
        .edit(Edit::ReorderTrack {
            track_id: original.tracks[4].id,
            index: 1,
        })
        .unwrap();
    assert_eq!(
        reopened
            .project
            .tracks
            .iter()
            .map(|track| track.id)
            .collect::<Vec<_>>(),
        [0, 4, 1, 2, 3, 5].map(|index| original.tracks[index].id)
    );
}

#[test]
fn batched_group_edits_validate_final_layout_and_persist() {
    let fixture = Fixture::new();
    let source = fixture.wav("group.wav", 48000, 2, 16, false);
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let track = session.project.tracks[0].id;
    session.project.tracks[0].clips[0].length_frames = 1200;
    let a = session.project.tracks[0].clips[0].clone();
    let b = daw_core::Clip {
        id: daw_core::Id::new_v4(),
        name: "B".into(),
        start_frame: 1200,
        source_offset_frame: 1200,
        ..a.clone()
    };
    session
        .project
        .edit(Edit::InsertClip {
            track_id: track,
            clip: b.clone(),
        })
        .unwrap();
    let place = |clip: &daw_core::Clip, start| Edit::Place {
        clip_id: clip.id,
        track_id: track,
        start,
        offset: clip.source_offset_frame,
        length: clip.length_frames,
        repeat: clip.repeat,
    };
    // Moving A first temporarily overlaps B. Validate only after both moves finish.
    session
        .project
        .edit(Edit::Batch(vec![place(&a, 1200), place(&b, 2400)]))
        .unwrap();
    let before = serde_json::to_value(&session.project).unwrap();
    for invalid in [
        Edit::Batch(vec![place(&a, 0), place(&b, 0)]),
        Edit::Batch(vec![
            place(&a, 0),
            Edit::InsertClip {
                track_id: daw_core::Id::new_v4(),
                clip: b.clone(),
            },
        ]),
        Edit::Batch(vec![
            place(&a, 0),
            Edit::Batch(vec![Edit::Place {
                clip_id: b.id,
                track_id: track,
                start: 2400,
                offset: 4700,
                length: 1200,
                repeat: None,
            }]),
        ]),
    ] {
        assert!(session.project.edit(invalid).is_err());
        assert_eq!(serde_json::to_value(&session.project).unwrap(), before);
    }
    let second = session.project.add_track().unwrap();
    let copies: Vec<_> = session.project.tracks[0]
        .clips
        .iter()
        .map(|clip| daw_core::Clip {
            id: daw_core::Id::new_v4(),
            start_frame: clip.start_frame + 4800,
            color: Some(RgbColor {
                r: 20,
                g: 80,
                b: 160,
            }),
            ..clip.clone()
        })
        .collect();
    session
        .project
        .edit(Edit::Batch(
            copies
                .iter()
                .map(|clip| Edit::InsertClip {
                    track_id: second,
                    clip: clip.clone(),
                })
                .collect(),
        ))
        .unwrap();
    assert_eq!(session.project.assets.len(), 1);
    assert_eq!(session.audio.len(), 1);
    let folder = fixture.0.join("project");
    session.save(&folder).unwrap();
    let loaded = Session::open(&folder).unwrap();
    assert_eq!(
        serde_json::to_value(&loaded.project.tracks).unwrap(),
        serde_json::to_value(&session.project.tracks).unwrap()
    );
    session
        .export(&fixture.0.join("before.wav"), false)
        .unwrap();
    loaded.export(&fixture.0.join("after.wav"), false).unwrap();
    assert_eq!(
        fs::read(fixture.0.join("before.wav")).unwrap(),
        fs::read(fixture.0.join("after.wav")).unwrap()
    );
}

#[test]
fn inserted_clip_snapshots_share_assets_persist_and_reject_invalid_placement() {
    let fixture = Fixture::new();
    let source = fixture.wav("copy.wav", 48000, 2, 16, false);
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let track = session.project.tracks[0].id;
    let original = session.project.tracks[0].clips[0].clone();
    let samples = session.audio[&original.asset_id].samples.clone();
    let copy = daw_core::Clip {
        id: daw_core::Id::new_v4(),
        start_frame: 6000,
        source_offset_frame: 1000,
        length_frames: 7500,
        repeat: Some(ClipLoop {
            length_frames: 2000,
            phase_frame: 700,
        }),
        color: Some(RgbColor {
            r: 100,
            g: 50,
            b: 150,
        }),
        ..original.clone()
    };
    session
        .project
        .edit(Edit::InsertClip {
            track_id: track,
            clip: copy.clone(),
        })
        .unwrap();
    assert_eq!(session.project.assets.len(), 1);
    assert_eq!(session.audio.len(), 1);
    assert!(std::sync::Arc::ptr_eq(
        &samples,
        &session.audio[&copy.asset_id].samples
    ));
    let before = serde_json::to_value(&session.project).unwrap();
    for failure in 0..7 {
        let mut invalid = copy.clone();
        invalid.id = daw_core::Id::new_v4();
        let mut destination = track;
        match failure {
            0 => invalid.id = copy.id,
            1 => invalid.asset_id = daw_core::Id::new_v4(),
            2 => invalid.start_frame = 100,
            3 => invalid.source_offset_frame = 4800,
            4 => invalid.start_frame = u64::MAX,
            5 => destination = daw_core::Id::new_v4(),
            _ => {
                invalid.repeat = Some(ClipLoop {
                    length_frames: 0,
                    phase_frame: 0,
                })
            }
        }
        assert!(
            session
                .project
                .edit(Edit::InsertClip {
                    track_id: destination,
                    clip: invalid
                })
                .is_err()
        );
        assert_eq!(serde_json::to_value(&session.project).unwrap(), before);
    }
    let folder = fixture.0.join("project");
    session.save(&folder).unwrap();
    let loaded = Session::open(&folder).unwrap();
    let pasted = &loaded.project.tracks[0].clips[1];
    assert_eq!(
        serde_json::to_value(pasted).unwrap(),
        serde_json::to_value(&copy).unwrap()
    );
    session
        .export(&fixture.0.join("before.wav"), false)
        .unwrap();
    loaded.export(&fixture.0.join("after.wav"), false).unwrap();
    assert_eq!(
        fs::read(fixture.0.join("before.wav")).unwrap(),
        fs::read(fixture.0.join("after.wav")).unwrap()
    );
}

#[test]
fn supported_encodings_and_resampling() {
    let f = Fixture::new();
    for channels in [1, 2] {
        for (bits, float) in [(16, false), (24, false), (32, true)] {
            let path = f.wav(
                &format!("{channels}-{bits}.wav"),
                44100,
                channels,
                bits,
                float,
            );
            let mut s = Session::default();
            s.import(&path, None, 0).unwrap();
            assert_eq!(s.project.assets[0].decoded_frame_count, 4800);
            assert_eq!(s.audio.values().next().unwrap().metadata.channels, channels);
        }
    }
    let unsupported = f.wav("three-channel.wav", 48000, 3, 16, false);
    assert!(Session::default().import(&unsupported, None, 0).is_err());
}

#[test]
fn save_reopen_export_repeatability_missing_and_shortened_sources() {
    let f = Fixture::new();
    let source = f.wav("source.wav", 48000, 2, 24, false);
    let mut s = Session::default();
    s.import(&source, None, 480).unwrap();
    let folder = f.0.join("project");
    s.save(&folder).unwrap();
    assert_eq!(s.source_path(&s.project.assets[0]).unwrap(), source);
    let loaded = Session::open(&folder).unwrap();
    let one = f.0.join("one.wav");
    let two = f.0.join("two.wav");
    s.export(&one, false).unwrap();
    loaded.export(&two, false).unwrap();
    assert_eq!(fs::read(&one).unwrap(), fs::read(&two).unwrap());
    assert!(s.export(&one, false).is_err());
    assert!(s.export(&source, true).is_err());
    assert_eq!(hound::WavReader::open(&one).unwrap().duration(), 5280);
    // A valid source that becomes shorter preserves the saved arrangement.
    let mut writer = hound::WavWriter::create(
        &source,
        hound::WavSpec {
            channels: 2,
            sample_rate: 48000,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for _ in 0..200 {
        writer.write_sample(0i32).unwrap();
    }
    writer.finalize().unwrap();
    let shorter = Session::open(&folder).unwrap();
    assert!(!shorter.warnings.is_empty());
    assert_eq!(shorter.project.end(), 5280);
    assert_eq!(shorter.plan().sample_at(5000), [0.0, 0.0]);
    fs::remove_file(source).unwrap();
    let mut missing = Session::open(&folder).unwrap();
    assert_eq!(missing.audio.len(), 0);
    assert!(!missing.warnings.is_empty());
    assert_eq!(missing.project.end(), 5280);
    missing.export(&f.0.join("missing.wav"), false).unwrap();
    missing.save(&folder).unwrap();
    assert_eq!(Session::open(&folder).unwrap().project.end(), 5280);
}

#[test]
fn edit_rejection_is_transactional_and_split_preserves_ranges() {
    let f = Fixture::new();
    let source = f.wav("source.wav", 48000, 1, 16, false);
    let mut s = Session::default();
    let first = s.import(&source, None, 0).unwrap();
    let track = s.project.tracks[0].id;
    s.import(&source, Some(track), 4800).unwrap();
    let original = serde_json::to_string(&s.project).unwrap();
    assert!(
        s.project
            .edit(Edit::Place {
                clip_id: first,
                track_id: track,
                start: 1,
                offset: 0,
                length: 4800,
                repeat: None
            })
            .is_err()
    );
    assert_eq!(original, serde_json::to_string(&s.project).unwrap());
    s.project
        .edit(Edit::Split {
            clip_id: first,
            at: 2400,
        })
        .unwrap();
    s.project.validate().unwrap();
    assert_eq!(s.project.tracks[0].clips.len(), 3);
    let right = s.project.tracks[0]
        .clips
        .iter()
        .find(|c| c.start_frame == 2400)
        .unwrap();
    assert_eq!(right.source_offset_frame, 2400);
}

#[test]
fn display_colors_persist_and_survive_clip_edits_without_changing_audio() {
    let f = Fixture::new();
    let source = f.wav("colors.wav", 48000, 2, 16, false);
    let mut session = Session::default();
    let clip = session.import(&source, None, 0).unwrap();
    let track = session.project.tracks[0].id;
    let track_color = RgbColor {
        r: 42,
        g: 31,
        b: 60,
    };
    let clip_color = Some(RgbColor {
        r: 150,
        g: 70,
        b: 30,
    });
    let audio = session.plan().sample_at(1234);
    session
        .project
        .edit(Edit::SetTrackColor {
            track_id: track,
            color: track_color,
        })
        .unwrap();
    session
        .project
        .edit(Edit::SetClipColor {
            clip_id: clip,
            color: clip_color,
        })
        .unwrap();
    assert_eq!(session.plan().sample_at(1234), audio);
    let before = serde_json::to_value(&session.project).unwrap();
    for command in [
        Edit::SetTrackColor {
            track_id: daw_core::Id::new_v4(),
            color: DEFAULT_TRACK_COLOR,
        },
        Edit::SetClipColor {
            clip_id: daw_core::Id::new_v4(),
            color: None,
        },
    ] {
        assert!(session.project.edit(command).is_err());
        assert_eq!(serde_json::to_value(&session.project).unwrap(), before);
    }
    session.save(&f.0.join("project")).unwrap();
    let mut loaded = Session::open(&f.0.join("project")).unwrap();
    assert_eq!(loaded.project.tracks[0].color, track_color);
    assert_eq!(loaded.project.tracks[0].clips[0].color, clip_color);
    let destination = loaded.project.add_track().unwrap();
    loaded
        .project
        .edit(Edit::Place {
            clip_id: clip,
            track_id: destination,
            start: 100,
            offset: 100,
            length: 4600,
            repeat: None,
        })
        .unwrap();
    loaded
        .project
        .edit(Edit::Split {
            clip_id: clip,
            at: 2400,
        })
        .unwrap();
    assert_eq!(loaded.project.tracks[0].color, track_color);
    assert_eq!(loaded.project.tracks[1].color, default_track_color(1));
    assert!(
        loaded.project.tracks[1]
            .clips
            .iter()
            .all(|c| c.color == clip_color)
    );
    for id in loaded.project.tracks[1]
        .clips
        .iter()
        .map(|c| c.id)
        .collect::<Vec<_>>()
    {
        loaded
            .project
            .edit(Edit::SetClipColor {
                clip_id: id,
                color: None,
            })
            .unwrap();
    }
    loaded
        .project
        .edit(Edit::SetTrackColor {
            track_id: track,
            color: DEFAULT_TRACK_COLOR,
        })
        .unwrap();
    loaded.save(&f.0.join("project")).unwrap();
    let reset = Session::open(&f.0.join("project")).unwrap();
    let manifest = serde_json::to_value(&reset.project).unwrap();
    assert!(
        reset
            .project
            .tracks
            .iter()
            .enumerate()
            .all(|(index, t)| t.color == default_track_color(index))
    );
    assert!(
        reset.project.tracks[1]
            .clips
            .iter()
            .all(|c| c.color.is_none())
    );
    assert_eq!(
        manifest["tracks"][0]["color"],
        serde_json::json!({"r":255,"g":112,"b":67})
    );
    assert!(manifest["tracks"][1]["clips"][0].get("color").is_none());
}

#[test]
fn older_manifests_use_default_colors_and_invalid_rgb_is_rejected() {
    let f = Fixture::new();
    let source = f.wav("default-colors.wav", 48000, 1, 16, false);
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    session.save(&f.0.join("project")).unwrap();
    let manifest = f.0.join("project/project.json");
    let mut original: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    assert_eq!(
        original["tracks"][0]["color"],
        serde_json::json!({"r":255,"g":112,"b":67})
    );
    original["tracks"][0]
        .as_object_mut()
        .unwrap()
        .remove("color");
    fs::write(&manifest, serde_json::to_vec(&original).unwrap()).unwrap();
    assert!(original["tracks"][0].get("color").is_none());
    assert!(original["tracks"][0]["clips"][0].get("color").is_none());
    let loaded = Session::open(&f.0.join("project")).unwrap();
    assert_eq!(loaded.project.tracks[0].color, DEFAULT_TRACK_COLOR);
    assert_eq!(loaded.project.tracks[0].clips[0].color, None);
    for path in ["/tracks/0/color", "/tracks/0/clips/0/color"] {
        for bad in [
            serde_json::json!(-1),
            serde_json::json!(256),
            serde_json::json!(12.5),
        ] {
            let mut value = original.clone();
            let parent = path.rsplit_once('/').unwrap().0;
            value.pointer_mut(parent).unwrap()["color"] =
                serde_json::json!({"r":bad,"g":30,"b":60});
            fs::write(&manifest, serde_json::to_vec(&value).unwrap()).unwrap();
            assert!(Session::open(&f.0.join("project")).is_err());
        }
    }
    original["tracks"][0]["clips"][0]["color"] = serde_json::Value::Null;
    fs::write(&manifest, serde_json::to_vec(&original).unwrap()).unwrap();
    assert_eq!(
        Session::open(&f.0.join("project")).unwrap().project.tracks[0].clips[0].color,
        None
    );
    original["tracks"][0]["color"] = serde_json::Value::Null;
    fs::write(&manifest, serde_json::to_vec(&original).unwrap()).unwrap();
    assert!(Session::open(&f.0.join("project")).is_err());
}

#[test]
fn missing_track_colors_get_the_palette_order_and_saved_colors_are_preserved() {
    let f = Fixture::new();
    let mut session = Session::default();
    for _ in 0..18 {
        session.project.add_track().unwrap();
    }
    let custom = RgbColor {
        r: 12,
        g: 34,
        b: 56,
    };
    session.project.tracks[3].color = custom;
    session.project.tracks[6].color = daw_core::LEGACY_CLIP_COLOR;
    session.save(&f.0).unwrap();
    let saved = Session::open(&f.0).unwrap();
    for (index, track) in saved.project.tracks.iter().enumerate() {
        assert_eq!(track.color, session.project.tracks[index].color);
    }
    let manifest = f.0.join("project.json");
    let mut value = serde_json::to_value(&saved.project).unwrap();
    for (index, track) in value["tracks"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .enumerate()
    {
        if index != 3 && index != 6 {
            track.as_object_mut().unwrap().remove("color");
        }
    }
    fs::write(&manifest, serde_json::to_vec(&value).unwrap()).unwrap();
    let mut loaded = Session::open(&f.0).unwrap();
    for (index, track) in loaded.project.tracks.iter().enumerate() {
        assert_eq!(
            track.color,
            match index {
                3 => custom,
                6 => daw_core::LEGACY_CLIP_COLOR,
                _ => default_track_color(index),
            }
        );
    }
    loaded.save(&f.0).unwrap();
    assert_eq!(
        serde_json::to_value(&Session::open(&f.0).unwrap().project).unwrap(),
        serde_json::to_value(&loaded.project).unwrap()
    );
    loaded.project.add_track().unwrap();
    assert_eq!(loaded.project.tracks[18].color, default_track_color(18));
}

#[test]
fn clip_repeats_save_reopen_move_split_and_export_without_copying_audio() {
    let f = Fixture::new();
    let source = f.wav("repeat.wav", 48000, 2, 24, false);
    let mut session = Session::default();
    let id = session.import(&source, None, 0).unwrap();
    let track = session.project.tracks[0].id;
    let asset = session.project.tracks[0].clips[0].asset_id;
    let samples = session.audio[&asset].samples.clone();
    let repeat = ClipLoop {
        length_frames: 2000,
        phase_frame: 700,
    };
    session
        .project
        .edit(Edit::Place {
            clip_id: id,
            track_id: track,
            start: 100,
            offset: 1000,
            length: 7500,
            repeat: Some(repeat),
        })
        .unwrap();
    let original = session.project.tracks[0].clips[0].clone();
    session.save(&f.0.join("project")).unwrap();
    let mut loaded = Session::open(&f.0.join("project")).unwrap();
    let clip = &loaded.project.tracks[0].clips[0];
    assert_eq!(clip.repeat, Some(repeat));
    assert_eq!(clip.length_frames, 7500);
    assert_eq!(clip.source_frame(2000), 1700);
    session.export(&f.0.join("one.wav"), false).unwrap();
    loaded.export(&f.0.join("two.wav"), false).unwrap();
    assert_eq!(
        fs::read(f.0.join("one.wav")).unwrap(),
        fs::read(f.0.join("two.wav")).unwrap()
    );
    assert_eq!(
        hound::WavReader::open(f.0.join("one.wav"))
            .unwrap()
            .duration(),
        7600
    );
    let destination = loaded.project.add_track().unwrap();
    loaded
        .project
        .edit(Edit::Place {
            clip_id: id,
            track_id: destination,
            start: 100,
            offset: 1000,
            length: 7500,
            repeat: Some(repeat),
        })
        .unwrap();
    loaded
        .project
        .edit(Edit::Split {
            clip_id: id,
            at: 2600,
        })
        .unwrap();
    let right = loaded.project.tracks[1]
        .clips
        .iter()
        .find(|c| c.start_frame == 2600)
        .unwrap();
    assert_eq!(right.source_offset_frame, 1000);
    assert_eq!(right.repeat.unwrap().phase_frame, 1200);
    for local in 0..right.length_frames {
        assert_eq!(
            right.source_frame(local),
            original.source_frame(local + 2500)
        );
    }
    assert_eq!(loaded.project.assets.len(), 1);
    assert!(std::sync::Arc::ptr_eq(
        &session.audio[&asset].samples,
        &samples
    ));
    let older =
        serde_json::to_value(&Session::open(&f.0.join("project")).unwrap().project).unwrap();
    let mut older = older;
    older["tracks"][0]["clips"][0]
        .as_object_mut()
        .unwrap()
        .remove("repeat");
    older["tracks"][0]["clips"][0]["length_frames"] = serde_json::json!(2000);
    let older: Project = serde_json::from_value(older).unwrap();
    older.validate().unwrap();
    assert_eq!(older.tracks[0].clips[0].repeat, None);
}

#[test]
fn invalid_clip_repeats_and_overlaps_are_rejected_transactionally() {
    let f = Fixture::new();
    let source = f.wav("repeat-bounds.wav", 48000, 1, 16, false);
    let mut session = Session::default();
    let id = session.import(&source, None, 0).unwrap();
    let track = session.project.tracks[0].id;
    session.import(&source, Some(track), 6000).unwrap();
    let before = serde_json::to_value(&session.project).unwrap();
    for (start, offset, length, repeat) in [
        (
            0,
            0,
            5500,
            ClipLoop {
                length_frames: 0,
                phase_frame: 0,
            },
        ),
        (
            0,
            0,
            5500,
            ClipLoop {
                length_frames: 1000,
                phase_frame: 1000,
            },
        ),
        (
            0,
            4000,
            5500,
            ClipLoop {
                length_frames: 1000,
                phase_frame: 0,
            },
        ),
        (
            0,
            u64::MAX,
            5500,
            ClipLoop {
                length_frames: 1000,
                phase_frame: 0,
            },
        ),
        (
            u64::MAX - 10,
            0,
            100,
            ClipLoop {
                length_frames: 1000,
                phase_frame: 0,
            },
        ),
        (
            0,
            0,
            6500,
            ClipLoop {
                length_frames: 1000,
                phase_frame: 0,
            },
        ),
    ] {
        assert!(
            session
                .project
                .edit(Edit::Place {
                    clip_id: id,
                    track_id: track,
                    start,
                    offset,
                    length,
                    repeat: Some(repeat)
                })
                .is_err()
        );
        assert_eq!(serde_json::to_value(&session.project).unwrap(), before);
    }
}

#[test]
fn tempo_edits_retain_clip_beats_and_source_metadata_across_save_and_render() {
    let f = Fixture::new();
    let source = f.wav("tempo.wav", 48000, 2, 16, false);
    let source_bytes = fs::read(&source).unwrap();
    let mut session = Session::default();
    session.import(&source, None, 48000).unwrap();
    session.import(&source, None, 72123).unwrap();
    for track in &mut session.project.tracks {
        let clip = &mut track.clips[0];
        clip.source_offset_frame = 600;
        clip.length_frames = 2400;
        clip.repeat = Some(ClipLoop {
            length_frames: 1200,
            phase_frame: 123,
        });
        clip.stretch = daw_core::ClipStretch::new(2, 3);
        clip.color = Some(DEFAULT_TRACK_COLOR);
    }
    session.prepare_stretches().unwrap();
    let prepared_count = session.stretched_audio.len();
    session.project.transport.playhead_frame = 1234;
    session.project.transport.r#loop = daw_core::Loop {
        enabled: true,
        start_frame: 100,
        end_frame: 4000,
    };
    let original = session.project.clone();
    let samples = session.audio[&original.assets[0].id].samples.clone();
    for bpm in [60.0, 123.5, 240.0] {
        session.project = original.clone();
        session.project.edit(Edit::SetTempo { bpm }).unwrap();
        for (track, before) in session.project.tracks.iter().zip(&original.tracks) {
            assert_eq!(track.id, before.id);
            let mut expected = before.clips[0].clone();
            expected.start_frame =
                (expected.start_frame as f64 * 120.0 / f64::from(bpm)).round() as u64;
            assert_eq!(
                serde_json::to_value(&track.clips[0]).unwrap(),
                serde_json::to_value(expected).unwrap()
            );
            let old_beats = before.clips[0].start_frame as f64 * 120.0 / (48000.0 * 60.0);
            let new_beats = track.clips[0].start_frame as f64 * f64::from(bpm) / (48000.0 * 60.0);
            assert!(
                (new_beats - old_beats).abs() <= f64::from(bpm) / (48000.0 * 60.0) * 0.5 + 1e-12
            );
        }
        let region = &session.project.transport.r#loop;
        assert_eq!(
            session.project.transport.playhead_frame,
            original.transport.playhead_frame
        );
        assert_eq!(region.enabled, original.transport.r#loop.enabled);
        assert_eq!(
            region.start_frame,
            (100.0 * 120.0 / f64::from(bpm)).ceil() as u64
        );
        assert_eq!(
            region.end_frame,
            (4000.0 * 120.0 / f64::from(bpm)).ceil() as u64
        );
        assert!(std::sync::Arc::ptr_eq(
            &samples,
            &session.audio[&original.assets[0].id].samples
        ));
        assert_eq!(session.stretched_audio.len(), prepared_count);
    }
    // Live playback uses the new positions, with the same prepared source samples.
    session.project.transport.r#loop.enabled = false;
    let plan = session.plan();
    let mut live = daw_engine::Renderer::new(plan.clone());
    live.seek(0);
    live.play();
    for frame in 0..26400 {
        assert_eq!(live.next_sample(), plan.sample_at(frame));
    }
    assert_eq!(plan.sample_at(47999), [0.0; 2]);
    let folder = f.0.join("project");
    session.save(&folder).unwrap();
    let loaded = Session::open(&folder).unwrap();
    assert_eq!(
        serde_json::to_value(&loaded.project).unwrap(),
        serde_json::to_value(&session.project).unwrap()
    );
    let before = f.0.join("before.wav");
    let after = f.0.join("after.wav");
    session.export(&before, false).unwrap();
    loaded.export(&after, false).unwrap();
    assert_eq!(fs::read(before).unwrap(), fs::read(after).unwrap());
    assert_eq!(fs::read(source).unwrap(), source_bytes);
}

#[test]
fn tempo_edits_reject_overlap_invalid_values_and_timeline_overflow_atomically() {
    let f = Fixture::new();
    let source = f.wav("tempo.wav", 48000, 2, 16, false);
    let mut session = Session::default();
    session.import(&source, None, 24000).unwrap();
    session.import(&source, None, 0).unwrap();
    let track = session.project.tracks[1].id;
    let mut second = session.project.tracks[1].clips[0].clone();
    second.id = daw_core::Id::new_v4();
    second.start_frame = second.length_frames;
    session
        .project
        .edit(Edit::InsertClip {
            track_id: track,
            clip: second,
        })
        .unwrap();
    session.project.transport.r#loop = daw_core::Loop {
        enabled: true,
        start_frame: 24000,
        end_frame: 96000,
    };
    let original = serde_json::to_value(&session.project).unwrap();
    for bpm in [240.0, f32::MAX, 0.0, -1.0, f32::NAN, f32::INFINITY] {
        assert!(session.project.edit(Edit::SetTempo { bpm }).is_err());
        assert_eq!(serde_json::to_value(&session.project).unwrap(), original);
    }
    session.project.edit(Edit::SetTempo { bpm: 120.0 }).unwrap();
    assert_eq!(serde_json::to_value(&session.project).unwrap(), original);
    // Adjacent exclusive endpoints are valid; speeding up creates an overlap.
    session.project.edit(Edit::SetTempo { bpm: 60.0 }).unwrap();
    session.project.edit(Edit::SetTempo { bpm: 120.0 }).unwrap();
    assert_eq!(serde_json::to_value(&session.project).unwrap(), original);
    session.project.tracks[0].clips[0].start_frame = u64::MAX - 4800;
    session.project.validate().unwrap();
    let before = serde_json::to_value(&session.project).unwrap();
    for bpm in [60.0, f32::MIN_POSITIVE] {
        assert!(session.project.edit(Edit::SetTempo { bpm }).is_err());
        assert_eq!(serde_json::to_value(&session.project).unwrap(), before);
    }
    session.project.tracks[0].clips[0].start_frame = u64::MAX / 2 - 1024;
    session.project.validate().unwrap();
    let before = serde_json::to_value(&session.project).unwrap();
    assert!(session.project.edit(Edit::SetTempo { bpm: 60.0 }).is_err());
    assert_eq!(serde_json::to_value(&session.project).unwrap(), before);
}

#[test]
fn tempo_changes_scale_enabled_and_disabled_selections_and_reject_invalid_ranges() {
    let f = Fixture::new();
    let source = f.wav("loop-tempo.wav", 48000, 2, 16, false);
    let mut session = Session::default();
    session.import(&source, None, 24000).unwrap();
    let base = session.project.clone();
    for enabled in [false, true] {
        for bpm in [60.0, 123.5, 240.0] {
            session.project = base.clone();
            session.project.transport.playhead_frame = 12345;
            session.project.transport.r#loop = daw_core::Loop {
                enabled,
                start_frame: 24000,
                end_frame: 96000,
            };
            session.project.edit(Edit::SetTempo { bpm }).unwrap();
            let region = &session.project.transport.r#loop;
            assert_eq!(region.enabled, enabled);
            assert_eq!(
                region.start_frame,
                (24000.0 * 120.0 / f64::from(bpm)).ceil() as u64
            );
            assert_eq!(
                region.end_frame,
                (96000.0 * 120.0 / f64::from(bpm)).ceil() as u64
            );
            assert_eq!(session.project.transport.playhead_frame, 12345);
            for (frame, old_beats) in [(region.start_frame, 1.0), (region.end_frame, 4.0)] {
                let beats = frame as f64 * f64::from(bpm) / (48000.0 * 60.0);
                assert!(
                    beats >= old_beats && beats - old_beats < f64::from(bpm) / (48000.0 * 60.0)
                );
            }
        }
    }
    for (region, expected_end) in [
        (base.transport.r#loop.clone(), 192_000),
        (daw_core::Loop::default(), 0),
    ] {
        session.project = base.clone();
        session.project.transport.r#loop = region;
        session.project.edit(Edit::SetTempo { bpm: 60.0 }).unwrap();
        let region = &session.project.transport.r#loop;
        assert!(!region.enabled);
        assert_eq!(region.start_frame, 0);
        assert_eq!(region.end_frame, expected_end);
    }
    for (start_frame, end_frame, bpm) in [(24000, u64::MAX, 60.0), (1, 2, f32::MAX)] {
        session.project = base.clone();
        session.project.transport.r#loop = daw_core::Loop {
            enabled: true,
            start_frame,
            end_frame,
        };
        session.project.validate().unwrap();
        let before = serde_json::to_value(&session.project).unwrap();
        assert!(session.project.edit(Edit::SetTempo { bpm }).is_err());
        assert_eq!(serde_json::to_value(&session.project).unwrap(), before);
    }
}

#[test]
fn tempo_round_trips_and_older_projects_use_the_default() {
    let f = Fixture::new();
    let mut session = Session::default();
    session.project.tempo_bpm = 97.25;
    session.save(&f.0).unwrap();
    assert_eq!(Session::open(&f.0).unwrap().project.tempo_bpm, 97.25);
    let manifest = f.0.join("project.json");
    let mut value: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    value.as_object_mut().unwrap().remove("tempo_bpm");
    fs::write(&manifest, serde_json::to_vec(&value).unwrap()).unwrap();
    assert_eq!(Session::open(&f.0).unwrap().project.tempo_bpm, 120.0);
    value["tempo_bpm"] = serde_json::json!(0.0);
    fs::write(&manifest, serde_json::to_vec(&value).unwrap()).unwrap();
    assert!(Session::open(&f.0).is_err());
}

#[test]
fn schema_version_is_ignored_and_invalid_structure_is_rejected() {
    let f = Fixture::new();
    let mut value = serde_json::to_value(Project::default()).unwrap();
    value["schema_version"] = serde_json::json!({"any":"value"});
    fs::write(
        f.0.join("project.json"),
        serde_json::to_vec(&value).unwrap(),
    )
    .unwrap();
    let s = Session::open(&f.0).unwrap();
    assert!(s.export(&f.0.join("empty.wav"), false).is_err());
    value["sample_rate_hz"] = serde_json::json!(22050);
    fs::write(
        f.0.join("project.json"),
        serde_json::to_vec(&value).unwrap(),
    )
    .unwrap();
    assert!(Session::open(&f.0).is_err());
}

#[test]
fn eight_tracks_save_reopen_export_and_solo_overrides_mute() {
    let f = Fixture::new();
    let source = f.wav("source.wav", 48000, 2, 24, false);
    let mut s = Session::default();
    for _ in 0..8 {
        s.import(&source, None, 0).unwrap();
    }
    let folder = f.0.join("project");
    s.save(&folder).unwrap();
    let reopened = Session::open(&folder).unwrap();
    assert_eq!(reopened.project.tracks.len(), 8);
    let original_export = f.0.join("original.wav");
    let reopened_export = f.0.join("reopened.wav");
    s.export(&original_export, false).unwrap();
    reopened.export(&reopened_export, false).unwrap();
    assert_eq!(
        fs::read(original_export).unwrap(),
        fs::read(reopened_export).unwrap()
    );
    let all = s.plan().sample_at(1200);
    s.project.tracks[0].muted = true;
    s.project.tracks[0].soloed = true;
    let solo = s.plan().sample_at(1200);
    assert!((all[0] - solo[0] * 8.0).abs() < 1e-6);
    s.project.tracks[0].soloed = false;
    let seven = s.plan().sample_at(1200);
    assert!((seven[0] - solo[0] * 7.0).abs() < 1e-6);
}

#[test]
fn save_as_keeps_sources_and_failed_save_preserves_manifest() {
    let f = Fixture::new();
    let source = f.wav("source.wav", 48000, 2, 16, false);
    let mut s = Session::default();
    s.import(&source, None, 0).unwrap();
    let original_folder = f.0.join("original");
    s.save(&original_folder).unwrap();
    let original = fs::read(original_folder.join("project.json")).unwrap();
    let destination = f.0.join("nested/other");
    s.save(&destination).unwrap();
    assert_eq!(s.source_path(&s.project.assets[0]).unwrap(), source);
    assert_eq!(Session::open(&destination).unwrap().audio.len(), 1);
    // An invalid live state fails before replacing the existing manifest.
    let saved = fs::read(destination.join("project.json")).unwrap();
    s.project.tracks[0].pan = 2.0;
    assert!(s.save(&destination).is_err());
    assert_eq!(fs::read(destination.join("project.json")).unwrap(), saved);
    assert_eq!(
        fs::read(original_folder.join("project.json")).unwrap(),
        original
    );
    s.project.tracks[0].pan = 0.0;
    let blocked = f.0.join("not-a-folder");
    fs::write(&blocked, b"existing file").unwrap();
    assert!(s.save(&blocked).is_err());
    assert_eq!(s.folder.as_ref().unwrap(), &destination);
    assert_eq!(fs::read(blocked).unwrap(), b"existing file");
}

#[test]
fn damaged_and_nonfinite_sources_fail_without_partial_import() {
    let f = Fixture::new();
    let truncated = f.wav("truncated.wav", 48000, 2, 16, false);
    let len = fs::metadata(&truncated).unwrap().len();
    fs::OpenOptions::new()
        .write(true)
        .open(&truncated)
        .unwrap()
        .set_len(len - 100)
        .unwrap();
    let mut s = Session::default();
    assert!(s.import(&truncated, None, 0).is_err());
    assert!(s.project.tracks.is_empty() && s.audio.is_empty());
    let path = f.0.join("nan.wav");
    let mut writer = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )
    .unwrap();
    writer.write_sample(f32::NAN).unwrap();
    writer.finalize().unwrap();
    assert!(s.import(&path, None, 0).is_err());
    assert!(s.project.tracks.is_empty() && s.audio.is_empty());
}

#[test]
fn export_preserves_float_headroom_then_warns_and_saturates() {
    let f = Fixture::new();
    let source = f.wav("source.wav", 48000, 2, 24, false);
    let mut s = Session::default();
    s.import(&source, None, 0).unwrap();
    s.project.master.gain_db = 24.0;
    assert!(s.plan().sample_at(1300)[0].abs() > 1.0);
    let output = f.0.join("clipped.wav");
    let warnings = s.export(&output, false).unwrap();
    assert!(warnings.iter().any(|w| w.contains("clipped")));
    let samples = hound::WavReader::open(output)
        .unwrap()
        .samples::<i32>()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(*samples.iter().max().unwrap(), 8_388_607);
    assert_eq!(*samples.iter().min().unwrap(), -8_388_608);
}

#[test]
fn stretched_clips_keep_sources_and_caches_through_trim_loop_split_copy_save_and_export() {
    let fixture = Fixture::new();
    let source = fixture.wav("source.wav", 48000, 2, 24, false);
    let original_file = fs::read(&source).unwrap();
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let asset = session.project.assets[0].id;
    let original_audio = session.audio[&asset].samples.clone();
    let original = session.project.tracks[0].clips[0].clone();
    let clip = &mut session.project.tracks[0].clips[0];
    clip.source_offset_frame = 1200;
    clip.length_frames = 2400;
    *clip = clip.stretched_to(0, 4800).unwrap();
    session.prepare_stretches().unwrap();
    let stretched = session.project.tracks[0].clips[0].clone();
    assert_eq!(stretched.source_offset_frame, 2400);
    let cached = session.audio_for_clip(&stretched).unwrap().samples.clone();
    assert_eq!(cached.len(), 9600);
    session.prepare_stretches().unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &cached,
        &session.audio_for_clip(&stretched).unwrap().samples
    ));
    assert!(std::sync::Arc::ptr_eq(
        &original_audio,
        &session.audio[&asset].samples
    ));
    assert_eq!(original.length_frames, 4800);
    // Restore the full source extent using stretched-frame coordinates.
    session.project.tracks[0].clips[0].length_frames = 9600 - stretched.source_offset_frame;
    session.project.validate().unwrap();
    session.project.tracks[0].clips[0] = stretched.clone();
    let clip = &mut session.project.tracks[0].clips[0];
    clip.repeat = Some(ClipLoop {
        length_frames: 4800,
        phase_frame: 300,
    });
    clip.length_frames = 7200;
    let id = clip.id;
    session
        .project
        .edit(Edit::Split {
            clip_id: id,
            at: 2400,
        })
        .unwrap();
    let second = session.project.add_track().unwrap();
    let copy = daw_core::Clip {
        id: daw_core::Id::new_v4(),
        ..session.project.tracks[0].clips[1].clone()
    };
    session
        .project
        .edit(Edit::InsertClip {
            track_id: second,
            clip: copy,
        })
        .unwrap();
    session.prepare_stretches().unwrap();
    assert_eq!(session.stretched_audio.len(), 1);
    let plan = session.plan();
    let mut live = daw_engine::Renderer::new(plan.clone());
    live.play();
    let block: Vec<_> = (0..7200).map(|_| live.next_sample()).collect();
    for frame in [1000, 3500, 6000] {
        let expected = plan.sample_at(frame as u64);
        for channel in 0..2 {
            assert!((block[frame][channel] - expected[channel]).abs() < 0.00001);
        }
    }
    let folder = fixture.0.join("project");
    session.save(&folder).unwrap();
    let loaded = Session::open(&folder).unwrap();
    assert_eq!(
        serde_json::to_value(&loaded.project.tracks).unwrap(),
        serde_json::to_value(&session.project.tracks).unwrap()
    );
    assert_eq!(loaded.stretched_audio.len(), 1);
    let before = fixture.0.join("before.wav");
    let after = fixture.0.join("after.wav");
    session.export(&before, false).unwrap();
    loaded.export(&after, false).unwrap();
    assert_eq!(fs::read(before).unwrap(), fs::read(after).unwrap());
    assert_eq!(fs::read(&source).unwrap(), original_file);
    // Old projects without the optional field retain normal source mapping.
    let mut json = serde_json::to_value(&loaded.project).unwrap();
    for track in json["tracks"].as_array_mut().unwrap() {
        for clip in track["clips"].as_array_mut().unwrap() {
            clip.as_object_mut().unwrap().remove("stretch");
        }
    }
    let old: Project = serde_json::from_value(json).unwrap();
    assert!(
        old.tracks
            .iter()
            .flat_map(|track| &track.clips)
            .all(|clip| clip.stretch.is_none())
    );
}

#[test]
fn stretch_overwrite_preserves_neighbor_audio_and_survives_save_render_and_reopen() {
    use daw_core::{Clip, ClipEdge, ClipStretch, Id};
    for edge in [ClipEdge::Left, ClipEdge::Right] {
        let fixture = Fixture::new();
        let source = fixture.wav("source.wav", 48000, 2, 16, false);
        let source_bytes = fs::read(&source).unwrap();
        let mut session = Session::default();
        session
            .import(
                &source,
                None,
                if edge == ClipEdge::Right { 400 } else { 1400 },
            )
            .unwrap();
        let primary = &mut session.project.tracks[0].clips[0];
        primary.length_frames = 600;
        let primary = primary.clone();
        let covered = Clip {
            id: Id::new_v4(),
            start_frame: 1050,
            length_frames: 200,
            source_offset_frame: 600,
            ..primary.clone()
        };
        let neighbor = Clip {
            id: Id::new_v4(),
            start_frame: if edge == ClipEdge::Right { 1400 } else { 400 },
            length_frames: 600,
            source_offset_frame: 1200,
            repeat: Some(ClipLoop {
                length_frames: 100,
                phase_frame: 25,
            }),
            stretch: ClipStretch::new(1, 2),
            ..primary.clone()
        };
        session.project.tracks[0]
            .clips
            .extend([covered.clone(), neighbor.clone()]);
        session.prepare_stretches().unwrap();
        let originals = session.audio[&primary.asset_id].samples.clone();
        let cached_neighbor = session.audio_for_clip(&neighbor).unwrap().samples.clone();
        let candidate = primary
            .stretched_to(if edge == ClipEdge::Right { 400 } else { 700 }, 1300)
            .unwrap();
        let preview = session
            .project
            .stretched_clips(std::slice::from_ref(&candidate), edge)
            .unwrap();
        session
            .project
            .edit(Edit::StretchClips {
                clips: vec![candidate],
                edge,
            })
            .unwrap();
        assert_eq!(format!("{:?}", session.project), format!("{preview:?}"));
        session.prepare_stretches().unwrap();
        assert_eq!(session.project.tracks[0].clips.len(), 2);
        let retained = session.project.tracks[0]
            .clips
            .iter()
            .find(|clip| clip.id == neighbor.id)
            .unwrap();
        assert_eq!(retained.length_frames, 300);
        assert_eq!(retained.stretch, neighbor.stretch);
        for local in 0..300 {
            assert_eq!(
                retained.source_frame(local),
                neighbor.source_frame(local + retained.start_frame - neighbor.start_frame)
            );
        }
        assert!(std::sync::Arc::ptr_eq(
            &cached_neighbor,
            &session.audio_for_clip(retained).unwrap().samples
        ));
        assert!(std::sync::Arc::ptr_eq(
            &originals,
            &session.audio[&primary.asset_id].samples
        ));
        let mut before = vec![[0.0; 2]; session.project.end() as usize];
        session.plan().render(0, &mut before);
        session.save(&fixture.0.join("project")).unwrap();
        session
            .export(&fixture.0.join("before.wav"), false)
            .unwrap();
        let reopened = Session::open(&fixture.0.join("project")).unwrap();
        let mut after = vec![[0.0; 2]; before.len()];
        reopened.plan().render(0, &mut after);
        assert_eq!(before, after);
        assert!(
            !reopened.project.tracks[0]
                .clips
                .iter()
                .any(|clip| clip.id == covered.id)
        );
        reopened
            .export(&fixture.0.join("after.wav"), false)
            .unwrap();
        assert_eq!(
            fs::read(fixture.0.join("before.wav")).unwrap(),
            fs::read(fixture.0.join("after.wav")).unwrap()
        );
        assert_eq!(fs::read(&source).unwrap(), source_bytes);
    }
}

#[test]
fn move_and_drop_middle_splits_preserve_audio_sources_caches_and_saved_results() {
    use daw_core::{Clip, ClipPlacement, ClipStretch, Id};
    for dropped in [false, true] {
        let fixture = Fixture::new();
        let source = fixture.wav("source.wav", 48000, 2, 16, false);
        let source_bytes = fs::read(&source).unwrap();
        let mut session = Session::default();
        session.import(&source, None, 0).unwrap();
        let neighbor = &mut session.project.tracks[0].clips[0];
        neighbor.length_frames = 12000;
        neighbor.source_offset_frame = 240;
        neighbor.repeat = Some(ClipLoop {
            length_frames: 600,
            phase_frame: 125,
        });
        neighbor.stretch = ClipStretch::new(1, 2);
        let neighbor = neighbor.clone();
        session.prepare_stretches().unwrap();
        let samples = session.audio[&neighbor.asset_id].samples.clone();
        let prepared = session.audio_for_clip(&neighbor).unwrap().samples.clone();
        let incoming_id = if dropped {
            let data = daw_media::decode_wav(&source).unwrap();
            session
                .import_decoded_overwrite(&source, data, Some(session.project.tracks[0].id), 3000)
                .unwrap()
        } else {
            let track = session.project.add_track().unwrap();
            let moving = Clip {
                id: Id::new_v4(),
                name: "Moved".into(),
                start_frame: 1000,
                source_offset_frame: 600,
                length_frames: 4800,
                repeat: None,
                ..neighbor.clone()
            };
            session
                .project
                .edit(Edit::InsertClip {
                    track_id: track,
                    clip: moving.clone(),
                })
                .unwrap();
            session
                .project
                .edit(Edit::OverwriteClips(vec![ClipPlacement {
                    track_id: session.project.tracks[0].id,
                    clip: Clip {
                        start_frame: 3000,
                        ..moving.clone()
                    },
                }]))
                .unwrap();
            assert!(session.project.tracks[1].clips.is_empty());
            moving.id
        };
        let pieces: Vec<_> = session.project.tracks[0]
            .clips
            .iter()
            .filter(|clip| clip.id != incoming_id)
            .collect();
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces[0].id, neighbor.id);
        assert_ne!(pieces[1].id, neighbor.id);
        assert_eq!((pieces[0].start_frame, pieces[0].end()), (0, 3000));
        assert_eq!((pieces[1].start_frame, pieces[1].end()), (7800, 12000));
        for piece in pieces {
            for local in 0..piece.length_frames {
                assert_eq!(
                    piece.source_frame(local),
                    neighbor.source_frame(local + piece.start_frame)
                );
            }
            assert!(std::sync::Arc::ptr_eq(
                &prepared,
                &session.audio_for_clip(piece).unwrap().samples
            ));
        }
        assert!(std::sync::Arc::ptr_eq(
            &samples,
            &session.audio[&neighbor.asset_id].samples
        ));
        let mut before = vec![[0.0; 2]; session.project.end() as usize];
        session.plan().render(0, &mut before);
        session.save(&fixture.0.join("project")).unwrap();
        session
            .export(&fixture.0.join("before.wav"), false)
            .unwrap();
        let reopened = Session::open(&fixture.0.join("project")).unwrap();
        let mut after = vec![[0.0; 2]; before.len()];
        reopened.plan().render(0, &mut after);
        assert_eq!(before, after);
        assert_eq!(
            reopened.project.tracks[0]
                .clips
                .iter()
                .map(|clip| clip.id)
                .collect::<Vec<_>>(),
            session.project.tracks[0]
                .clips
                .iter()
                .map(|clip| clip.id)
                .collect::<Vec<_>>()
        );
        reopened
            .export(&fixture.0.join("after.wav"), false)
            .unwrap();
        assert_eq!(
            fs::read(fixture.0.join("before.wav")).unwrap(),
            fs::read(fixture.0.join("after.wav")).unwrap()
        );
        assert_eq!(fs::read(&source).unwrap(), source_bytes);
    }
}

#[test]
fn invalid_overwrite_import_retains_assets_clips_and_decoded_audio() {
    let fixture = Fixture::new();
    let source = fixture.wav("source.wav", 48000, 1, 16, false);
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let before = format!("{:?}", session.project);
    let audio_count = session.audio.len();
    let data = daw_media::decode_wav(&source).unwrap();
    assert!(
        session
            .import_decoded_overwrite(&source, data.clone(), Some(daw_core::Id::new_v4()), 20)
            .is_err()
    );
    assert!(
        session
            .import_decoded_overwrite(&source, data, None, u64::MAX - 10)
            .is_err()
    );
    assert_eq!(format!("{:?}", session.project), before);
    assert_eq!(session.audio.len(), audio_count);
}

#[test]
fn mp3_export_converts_high_processing_rates_with_correct_duration() {
    use daw_media::{ExportFormat, ExportSettings};
    use symphonia::core::{
        codecs::DecoderOptions, formats::FormatOptions, io::MediaSourceStream,
        meta::MetadataOptions, probe::Hint,
    };
    let fixture = Fixture::new();
    let source = fixture.wav("rates.wav", 96_000, 2, 16, false);
    let mut original = Session::default();
    original.import(&source, None, 0).unwrap();
    for rate in daw_core::SAMPLE_RATES {
        let session = original.with_audio_settings(rate, 64).unwrap();
        let output = fixture.0.join(format!("{rate}.mp3"));
        session
            .export_with_settings(
                &output,
                false,
                ExportSettings {
                    format: ExportFormat::Mp3,
                    ..Default::default()
                },
            )
            .unwrap();
        let mss = MediaSourceStream::new(
            Box::new(fs::File::open(output).unwrap()),
            Default::default(),
        );
        let mut hint = Hint::new();
        hint.with_extension("mp3");
        let mut format = symphonia::default::get_probe()
            .format(
                &hint,
                mss,
                &FormatOptions {
                    enable_gapless: true,
                    ..Default::default()
                },
                &MetadataOptions::default(),
            )
            .unwrap()
            .format;
        let track = format.default_track().unwrap();
        let output_rate = rate.min(48_000);
        assert_eq!(track.codec_params.sample_rate, Some(output_rate));
        let mut decoder = symphonia::default::get_codecs()
            .make(&track.codec_params, &DecoderOptions::default())
            .unwrap();
        let mut frames = 0;
        loop {
            let packet = match format.next_packet() {
                Ok(packet) => packet,
                Err(symphonia::core::errors::Error::IoError(error))
                    if error.kind() == std::io::ErrorKind::UnexpectedEof =>
                {
                    break;
                }
                Err(error) => panic!("{error}"),
            };
            frames += decoder.decode(&packet).unwrap().frames();
        }
        assert_eq!(frames, output_rate as usize / 10, "processing rate {rate}");
    }
}

#[test]
fn midi_patterns_instruments_and_mixed_audio_round_trip_and_export_without_source_paths() {
    use daw_core::{MidiNote, MidiPattern, TrackKind, Waveform};
    use daw_media::{ExportSettings, WavCodec};
    let fixture = Fixture::new();
    let mut session = Session::default();
    let track = session.project.add_midi_track().unwrap();
    session.project.tracks[0].instrument = Some(daw_core::OscillatorSettings::default().into());
    session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0]
        .oscillators[0]
        .waveform = Waveform::Triangle;
    session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0]
        .oscillators
        .extend([
            daw_core::OscillatorSettings {
                waveform: Waveform::Square,
                transpose: -12,
                gain_db: -18.0,
                muted: true,
                ..Default::default()
            },
            daw_core::OscillatorSettings {
                waveform: Waveform::Saw,
                transpose: 12,
                gain_db: -24.0,
                ..Default::default()
            },
        ]);
    // Persist independent curve choices and retained amounts, including Linear's amount.
    let envelope = &mut session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0]
        .envelopes[0]
        .settings;
    envelope.attack.time_ms = 37.0;
    envelope.attack.shape = daw_core::CurveShape::Logarithmic;
    envelope.attack.amount = 0.7;
    envelope.decay.time_ms = 83.0;
    envelope.decay.shape = daw_core::CurveShape::SCurve;
    envelope.decay.amount = 0.3;
    envelope.sustain = 0.62;
    envelope.release.time_ms = 310.0;
    envelope.release.shape = daw_core::CurveShape::Linear;
    envelope.release.amount = 0.9;
    let mut second_layer = daw_core::InstrumentLayerSettings::default();
    second_layer.oscillators.push(daw_core::OscillatorSettings {
        waveform: daw_core::Waveform::Sine,
        transpose: -12,
        gain_db: -18.0,
        ..Default::default()
    });
    second_layer.install_amplitude_envelope();
    second_layer.envelopes[0].settings.attack.time_ms = 25.0;
    second_layer.envelopes[0].settings.release.time_ms = 700.0;
    session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers
        .push(second_layer);
    session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers
        .push(daw_core::InstrumentLayerSettings::default());
    let layers = &mut session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers;
    layers[0].name = "Lead 🎹".into();
    layers[1].name = "Bass".into();
    layers[2].name = "Unused".into();
    layers[0].gain_db = -3.0;
    layers[0].pan = -0.5;
    layers[1].gain_db = -6.0;
    layers[1].pan = 0.65;
    layers[0].soloed = true;
    layers[1].soloed = true;
    layers[2].muted = true;
    layers[0].envelopes[0].enabled = false;
    layers[0].amplitude.enabled = false;
    layers[1].oscillator_enabled = false;
    layers[0].collapsed = true;
    layers[0].oscillator_collapsed = true;
    layers[1].envelopes[0].collapsed = true;
    layers.swap(0, 1);
    let clip = session.project.add_midi_pattern(track, 0).unwrap();
    session
        .project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: MidiPattern {
                length_ticks: 960,
                notes: vec![MidiNote {
                    id: daw_core::Id::new_v4(),
                    start_tick: 0,
                    length_ticks: 960,
                    pitch: 69,
                    velocity: 100,
                }],
            },
        })
        .unwrap();
    // Round-trip and export a chord through the same persisted source format.
    let mut chord = session
        .project
        .assets
        .last()
        .unwrap()
        .midi_pattern
        .clone()
        .unwrap();
    chord.notes.push(MidiNote {
        id: daw_core::Id::new_v4(),
        pitch: 72,
        ..chord.notes[0].clone()
    });
    session
        .project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: chord,
        })
        .unwrap();
    let source = fixture.wav("source.wav", 48_000, 2, 16, false);
    session.import(&source, None, 0).unwrap();
    let folder = fixture.0.join("project");
    session.save(&folder).unwrap();
    let restored = Session::open(&folder).unwrap();
    assert!(restored.warnings.is_empty());
    assert_eq!(restored.project.tracks[0].kind, TrackKind::Midi);
    assert_eq!(
        restored.project.tracks[0].instrument,
        session.project.tracks[0].instrument
    );
    assert_eq!(
        restored.project.assets[2].midi_pattern,
        session.project.assets[2].midi_pattern
    );
    let settings = ExportSettings {
        wav_codec: WavCodec::Float32,
        ..Default::default()
    };
    let first = fixture.0.join("first.wav");
    let second = fixture.0.join("second.wav");
    session
        .export_with_settings(&first, false, settings)
        .unwrap();
    restored
        .export_with_settings(&second, false, settings)
        .unwrap();
    assert_eq!(fs::read(&first).unwrap(), fs::read(&second).unwrap());
    let samples = hound::WavReader::open(&first)
        .unwrap()
        .samples::<f32>()
        .map(Result::unwrap)
        .collect::<Vec<_>>();
    assert!(samples[12_000..24_000].iter().any(|x| x.abs() > 0.02));
    let mut save_as = restored;
    save_as.save(&fixture.0.join("another")).unwrap();
    assert!(
        Session::open(&fixture.0.join("another"))
            .unwrap()
            .warnings
            .is_empty()
    );
    assert_eq!(
        Session::open(&fixture.0.join("another"))
            .unwrap()
            .project
            .tracks[0]
            .instrument,
        save_as.project.tracks[0].instrument
    );
    let changed = save_as.with_audio_settings(44_100, 128).unwrap();
    assert_eq!(changed.project.tracks[0].clips[0].length_frames, 22_050);
    changed
        .export_with_settings(&fixture.0.join("resampled.wav"), false, settings)
        .unwrap();
    let mp3 = ExportSettings {
        format: daw_media::ExportFormat::Mp3,
        ..settings
    };
    changed
        .export_with_settings(&fixture.0.join("pattern.mp3"), false, mp3)
        .unwrap();
}

#[test]
fn silent_fader_gain_survives_save_reopen_playback_and_float_export() {
    use daw_core::SILENT_GAIN_DB;
    use daw_media::{ExportSettings, WavCodec};
    let fixture = Fixture::new();
    let source = fixture.wav("silence-source.wav", 48_000, 2, 16, false);
    let bytes = fs::read(&source).unwrap();
    let mut original = Session::default();
    original.import(&source, None, 0).unwrap();
    assert_ne!(original.plan().sample_at(1000), [0.0; 2]);
    for master in [false, true] {
        let mut session = original.clone();
        if master {
            session.project.master.gain_db = SILENT_GAIN_DB;
        } else {
            session.project.tracks[0].gain_db = SILENT_GAIN_DB;
        }
        session.project.validate().unwrap();
        let folder = fixture.0.join(if master {
            "master-silent"
        } else {
            "track-silent"
        });
        session.save(&folder).unwrap();
        let loaded = Session::open(&folder).unwrap();
        assert_eq!(
            loaded.project.master.gain_db,
            session.project.master.gain_db
        );
        assert_eq!(
            loaded.project.tracks[0].gain_db,
            session.project.tracks[0].gain_db
        );
        assert!(!loaded.project.tracks[0].muted && !loaded.project.tracks[0].soloed);
        let plan = loaded.plan();
        assert_eq!(plan.sample_at(1000), [0.0; 2]);
        let mut renderer = daw_engine::Renderer::new(plan);
        renderer.play();
        for _ in 0..loaded.project.end() {
            assert_eq!(renderer.next_sample(), [0.0; 2]);
        }
        let output = fixture
            .0
            .join(if master { "master.wav" } else { "track.wav" });
        loaded
            .export_with_settings(
                &output,
                false,
                ExportSettings {
                    wav_codec: WavCodec::Float32,
                    ..Default::default()
                },
            )
            .unwrap();
        let mut reader = hound::WavReader::open(output).unwrap();
        assert!(reader.samples::<f32>().all(|sample| sample.unwrap() == 0.0));
    }
    assert_eq!(fs::read(source).unwrap(), bytes);
}

#[test]
fn silent_oscillator_survives_save_reopen_playback_and_float_export() {
    use daw_core::{MidiNote, MidiPattern, SILENT_GAIN_DB};
    use daw_media::{ExportSettings, WavCodec};
    let fixture = Fixture::new();
    let mut session = Session::default();
    let track = session.project.add_midi_track().unwrap();
    let clip = session.project.add_midi_pattern(track, 0).unwrap();
    session
        .project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: MidiPattern {
                length_ticks: 960,
                notes: vec![MidiNote {
                    id: daw_core::Id::new_v4(),
                    start_tick: 0,
                    length_ticks: 960,
                    pitch: 69,
                    velocity: 100,
                }],
            },
        })
        .unwrap();
    let assets = serde_json::to_value(&session.project.assets).unwrap();
    let mut instrument: daw_core::InstrumentSettings =
        daw_core::OscillatorSettings::default().into();
    instrument.layers[0].oscillators[0].gain_db = SILENT_GAIN_DB;
    session
        .project
        .edit(Edit::SetInstrument {
            track_id: track,
            instrument: Some(instrument),
        })
        .unwrap();
    let folder = fixture.0.join("silent-oscillator");
    session.save(&folder).unwrap();
    let mut loaded = Session::open(&folder).unwrap();
    assert!(loaded.warnings.is_empty());
    assert_eq!(
        loaded.project.tracks[0].instrument.as_ref().unwrap().layers[0].oscillators[0].gain_db,
        SILENT_GAIN_DB
    );
    assert_eq!(
        serde_json::to_value(&loaded.project.assets).unwrap(),
        assets
    );
    let mut renderer = daw_engine::Renderer::new(loaded.plan());
    renderer.play();
    for _ in 0..loaded.project.end() {
        assert_eq!(renderer.next_sample(), [0.0; 2]);
    }
    let output = fixture.0.join("silent-oscillator.wav");
    loaded
        .export_with_settings(
            &output,
            false,
            ExportSettings {
                wav_codec: WavCodec::Float32,
                ..Default::default()
            },
        )
        .unwrap();
    assert!(
        hound::WavReader::open(output)
            .unwrap()
            .samples::<f32>()
            .all(|sample| sample.unwrap() == 0.0)
    );
    let mut instrument = loaded.project.tracks[0].instrument.clone().unwrap();
    instrument.layers[0].oscillators[0].gain_db = 0.0;
    loaded
        .project
        .edit(Edit::SetInstrument {
            track_id: track,
            instrument: Some(instrument),
        })
        .unwrap();
    let mut renderer = daw_engine::Renderer::new(loaded.plan());
    renderer.play();
    assert!((0..loaded.project.end()).any(|_| {
        renderer
            .next_sample()
            .iter()
            .any(|sample| sample.abs() > 0.02)
    }));
    assert_eq!(
        serde_json::to_value(&loaded.project.assets).unwrap(),
        assets
    );
}

fn assert_float_export_parity(
    session: &Session,
    output: &std::path::Path,
) -> (Vec<[f32; 2]>, Vec<f32>) {
    use daw_media::{ExportSettings, WavCodec};

    session
        .export_with_settings(
            output,
            false,
            ExportSettings {
                wav_codec: WavCodec::Float32,
                ..Default::default()
            },
        )
        .unwrap();
    let exported: Vec<f32> = hound::WavReader::open(output)
        .unwrap()
        .samples::<f32>()
        .map(Result::unwrap)
        .collect();
    let mut rendered = vec![[0.0; 2]; session.project.end() as usize];
    daw_engine::Renderer::new(session.plan()).render_offline(&mut rendered);
    assert!(
        exported
            .iter()
            .copied()
            .eq(rendered.iter().flatten().copied()),
        "export must match rendered PCM"
    );
    (rendered, exported)
}

#[test]
fn eq_save_reopen_save_as_rate_change_and_float_export_use_the_same_settings_and_audio() {
    use daw_core::{EffectInstance, EffectSettings};
    let fixture = Fixture::new();
    let source = fixture.wav("eq-source.wav", 48000, 2, 32, true);
    let bytes = fs::read(&source).unwrap();
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let mut eq = EffectInstance::equalizer();
    let EffectSettings::Eq3(settings) = &mut eq.unit else {
        unreachable!()
    };
    settings.collapsed = true;
    settings.bands[1].frequency_hz = 440.0;
    settings.bands[1].gain_db = 12.0;
    settings.bands[0].enabled = false;
    session
        .project
        .edit(Edit::SetEffects {
            track_id: session.project.tracks[0].id,
            effects: vec![eq.clone()],
            compact: true,
        })
        .unwrap();
    let first = fixture.0.join("eq-first");
    session.save(&first).unwrap();
    let mut loaded = Session::open(&first).unwrap();
    assert_eq!(loaded.project.tracks[0].effects, vec![eq.clone()]);
    assert!(loaded.project.tracks[0].effects_compact);
    let second = fixture.0.join("eq-second");
    loaded.save(&second).unwrap();
    let loaded = Session::open(&second).unwrap();
    assert_eq!(loaded.project.tracks[0].effects, vec![eq.clone()]);
    let changed = loaded.with_audio_settings(96000, 128).unwrap();
    assert_eq!(changed.project.tracks[0].effects, vec![eq]);
    assert!(changed.project.tracks[0].effects_compact);
    let output = fixture.0.join("equalized.wav");
    let (rendered, _) = assert_float_export_parity(&loaded, &output);
    let mut dry = loaded.clone();
    dry.project.tracks[0].effects.clear();
    let mut dry_audio = vec![[0.0; 2]; rendered.len()];
    daw_engine::Renderer::new(dry.plan()).render_offline(&mut dry_audio);
    assert!(rendered[1000][0].abs() > dry_audio[1000][0].abs() * 2.0);
    assert_eq!(fs::read(source).unwrap(), bytes);
}

#[test]
fn drive_save_reopen_save_as_rate_change_and_float_export_preserve_the_effect() {
    use daw_core::{
        DriveColorShape, DriveV2Clip, DriveV2ColorShape, DriveV2Settings, EffectInstance,
        EffectSettings,
    };
    let fixture = Fixture::new();
    let source = fixture.wav("drive-source.wav", 48000, 2, 32, true);
    let bytes = fs::read(&source).unwrap();
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let mut drive = EffectInstance::drive();
    let EffectSettings::Drive(settings) = &mut drive.unit else {
        unreachable!()
    };
    settings.collapsed = true;
    settings.color_shape = DriveColorShape::MidHumpBassCut;
    settings.color_frequency_hz = 1250.0;
    settings.color_strength = 0.7;
    settings.gain = 0.9;
    settings.tone = 0.3;
    settings.volume_db = -9.0;
    let migrated = EffectInstance {
        id: drive.id,
        unit: EffectSettings::DriveV2(DriveV2Settings {
            collapsed: true,
            color_enabled: true,
            color_shape: DriveV2ColorShape::MidHumpBassCut,
            color_frequency_hz: 1250.0,
            color_strength: 0.7,
            gain: 0.9,
            tone: 0.3,
            level_db: -9.0,
            input_gain_db: 0.0,
            dry_wet: 1.0,
            clip: DriveV2Clip::Soft,
            ..Default::default()
        }),
    };
    session
        .project
        .edit(Edit::SetEffects {
            track_id: session.project.tracks[0].id,
            effects: vec![drive.clone()],
            compact: true,
        })
        .unwrap();
    let first = fixture.0.join("drive-first");
    session.save(&first).unwrap();
    let mut loaded = Session::open(&first).unwrap();
    assert_eq!(loaded.project.tracks[0].effects, vec![migrated.clone()]);
    assert!(loaded.project.tracks[0].effects_compact);
    let second = fixture.0.join("drive-second");
    loaded.save(&second).unwrap();
    let loaded = Session::open(&second).unwrap();
    assert_eq!(loaded.project.tracks[0].effects, vec![migrated.clone()]);
    let changed = loaded.with_audio_settings(96000, 128).unwrap();
    assert_eq!(changed.project.tracks[0].effects, vec![migrated]);
    let output = fixture.0.join("driven.wav");
    let (rendered, _) = assert_float_export_parity(&loaded, &output);
    let mut legacy_audio = vec![[0.0; 2]; rendered.len()];
    daw_engine::Renderer::new(session.plan()).render_offline(&mut legacy_audio);
    assert_eq!(rendered, legacy_audio);
    let mut dry = loaded.clone();
    dry.project.tracks[0].effects.clear();
    let mut dry_audio = vec![[0.0; 2]; rendered.len()];
    daw_engine::Renderer::new(dry.plan()).render_offline(&mut dry_audio);
    assert!(
        rendered
            .iter()
            .zip(dry_audio)
            .any(|(wet, dry)| (wet[0] - dry[0]).abs() > 0.01)
    );
    assert_eq!(fs::read(source).unwrap(), bytes);
}

#[test]
fn auto_filter_save_reopen_rate_change_and_float_export_preserve_the_effect() {
    use daw_core::{EffectInstance, EffectSettings, LfoRateMode, LfoWave, NoteRate};
    let fixture = Fixture::new();
    let source = fixture.wav("auto-filter-source.wav", 48000, 2, 32, true);
    let bytes = fs::read(&source).unwrap();
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let mut drive = EffectInstance::auto_filter();
    let EffectSettings::AutoFilter(settings) = &mut drive.unit else {
        unreachable!()
    };
    settings.collapsed = true;
    settings.wave = LfoWave::SawDown;
    settings.rate_mode = LfoRateMode::Note;
    settings.note_rate = NoteRate(14);
    settings.strength_octaves = 2.0;
    settings.stereo_phase_degrees = -90.0;
    settings.sync_phase_degrees = 120.0;
    settings.frequency_hz = 300.0;
    settings.q = 2.0;
    settings.level_db = -6.0;
    settings.dry_wet = 0.8;
    session
        .project
        .edit(Edit::SetEffects {
            track_id: session.project.tracks[0].id,
            effects: vec![drive.clone()],
            compact: true,
        })
        .unwrap();
    let first = fixture.0.join("auto-filter-first");
    session.save(&first).unwrap();
    let mut loaded = Session::open(&first).unwrap();
    assert_eq!(loaded.project.tracks[0].effects, vec![drive.clone()]);
    assert!(loaded.project.tracks[0].effects_compact);
    let second = fixture.0.join("auto-filter-second");
    loaded.save(&second).unwrap();
    let loaded = Session::open(&second).unwrap();
    assert_eq!(loaded.project.tracks[0].effects, vec![drive.clone()]);
    let changed = loaded.with_audio_settings(96000, 128).unwrap();
    assert_eq!(changed.project.tracks[0].effects, vec![drive]);
    let output = fixture.0.join("filtered.wav");
    let (rendered, _) = assert_float_export_parity(&loaded, &output);
    let mut dry = loaded.clone();
    dry.project.tracks[0].effects.clear();
    let mut dry_audio = vec![[0.0; 2]; rendered.len()];
    daw_engine::Renderer::new(dry.plan()).render_offline(&mut dry_audio);
    assert!(
        rendered
            .iter()
            .zip(dry_audio)
            .any(|(wet, dry)| (wet[0] - dry[0]).abs() > 0.01)
    );
    assert_eq!(fs::read(source).unwrap(), bytes);
}

#[test]
fn compressor_save_open_save_as_rate_change_and_export_keep_settings_and_audio() {
    use daw_core::{CompressorDetection, EffectInstance, EffectSettings};
    let fixture = Fixture::new();
    let source = fixture.wav("compressor-source.wav", 48000, 2, 32, true);
    let original = fs::read(&source).unwrap();
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let mut effect = EffectInstance::compressor();
    let EffectSettings::Compressor(settings) = &mut effect.unit else {
        unreachable!()
    };
    settings.threshold_db = -36.0;
    settings.detection = CompressorDetection::Rms;
    settings.attack_ms = 0.1;
    settings.knee_db = 12.0;
    settings.level_db = 3.0;
    settings.dry_wet = 0.75;
    settings.collapsed = true;
    session
        .project
        .edit(Edit::SetEffects {
            track_id: session.project.tracks[0].id,
            effects: vec![effect.clone()],
            compact: true,
        })
        .unwrap();
    let first = fixture.0.join("compressor-first");
    session.save(&first).unwrap();
    let mut loaded = Session::open(&first).unwrap();
    assert_eq!(loaded.project.tracks[0].effects, vec![effect.clone()]);
    assert!(loaded.project.tracks[0].effects_compact);
    let second = fixture.0.join("compressor-second");
    loaded.save(&second).unwrap();
    let loaded = Session::open(&second).unwrap();
    assert_eq!(loaded.project.tracks[0].effects, vec![effect.clone()]);
    let changed = loaded.with_audio_settings(96000, 128).unwrap();
    assert_eq!(changed.project.tracks[0].effects, vec![effect]);
    let output = fixture.0.join("compressed.wav");
    let (rendered, _) = assert_float_export_parity(&loaded, &output);
    let mut dry = loaded;
    dry.project.tracks[0].effects.clear();
    let mut dry_audio = vec![[0.0; 2]; rendered.len()];
    daw_engine::Renderer::new(dry.plan()).render_offline(&mut dry_audio);
    assert!(
        rendered
            .iter()
            .zip(dry_audio)
            .any(|(a, b)| (a[0] - b[0]).abs() > 0.01)
    );
    assert_eq!(fs::read(source).unwrap(), original);
}

#[test]
fn ott_save_open_save_as_rate_change_and_export_keep_settings_and_audio() {
    use daw_core::{CompressorDetection, EffectInstance, EffectSettings};
    let fixture = Fixture::new();
    let source = fixture.wav("ott-source.wav", 48000, 2, 32, true);
    let original = fs::read(&source).unwrap();
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let mut effect = EffectInstance::ott();
    let EffectSettings::Ott(settings) = &mut effect.unit else {
        unreachable!()
    };
    settings.low_frequency_hz = 150.0;
    settings.high_frequency_hz = 3500.0;
    settings.bands[1].depth = 0.6;
    settings.detection = CompressorDetection::Rms;
    settings.bands[0].attack_ms = 0.1;
    settings.bands[2].output_db = -3.0;
    settings.level_db = 3.0;
    settings.dry_wet = 0.75;
    settings.collapsed = true;
    session
        .project
        .edit(Edit::SetEffects {
            track_id: session.project.tracks[0].id,
            effects: vec![effect.clone()],
            compact: true,
        })
        .unwrap();
    let first = fixture.0.join("ott-first");
    session.save(&first).unwrap();
    let mut loaded = Session::open(&first).unwrap();
    assert_eq!(loaded.project.tracks[0].effects, vec![effect.clone()]);
    assert!(loaded.project.tracks[0].effects_compact);
    let second = fixture.0.join("ott-second");
    loaded.save(&second).unwrap();
    let loaded = Session::open(&second).unwrap();
    assert_eq!(loaded.project.tracks[0].effects, vec![effect.clone()]);
    let changed = loaded.with_audio_settings(96000, 128).unwrap();
    assert_eq!(changed.project.tracks[0].effects, vec![effect]);
    let output = fixture.0.join("compressed.wav");
    let (rendered, _) = assert_float_export_parity(&loaded, &output);
    let mut dry = loaded;
    dry.project.tracks[0].effects.clear();
    let mut dry_audio = vec![[0.0; 2]; rendered.len()];
    daw_engine::Renderer::new(dry.plan()).render_offline(&mut dry_audio);
    assert!(
        rendered
            .iter()
            .zip(dry_audio)
            .any(|(a, b)| (a[0] - b[0]).abs() > 0.01)
    );
    assert_eq!(fs::read(source).unwrap(), original);
}

#[test]
fn master_effects_save_open_rate_change_and_export_use_the_master_bus() {
    use daw_core::{CompressorDetection, EffectInstance, EffectSettings};
    let fixture = Fixture::new();
    let source = fixture.wav("compressor-source.wav", 48000, 2, 32, true);
    let original = fs::read(&source).unwrap();
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let mut effect = EffectInstance::compressor();
    let EffectSettings::Compressor(settings) = &mut effect.unit else {
        unreachable!()
    };
    settings.threshold_db = -36.0;
    settings.detection = CompressorDetection::Rms;
    settings.attack_ms = 0.1;
    settings.knee_db = 12.0;
    settings.level_db = 3.0;
    settings.dry_wet = 0.75;
    settings.collapsed = true;
    session
        .project
        .edit(Edit::SetMasterEffects {
            effects: vec![effect.clone()],
            compact: true,
        })
        .unwrap();
    let first = fixture.0.join("compressor-first");
    session.save(&first).unwrap();
    let mut loaded = Session::open(&first).unwrap();
    assert_eq!(loaded.project.master.effects, vec![effect.clone()]);
    assert!(loaded.project.master.effects_compact);
    let second = fixture.0.join("compressor-second");
    loaded.save(&second).unwrap();
    let loaded = Session::open(&second).unwrap();
    assert_eq!(loaded.project.master.effects, vec![effect.clone()]);
    let changed = loaded.with_audio_settings(96000, 128).unwrap();
    assert_eq!(changed.project.master.effects, vec![effect]);
    let output = fixture.0.join("compressed.wav");
    let (rendered, _) = assert_float_export_parity(&loaded, &output);
    let mut dry = loaded;
    dry.project.master.effects.clear();
    let mut dry_audio = vec![[0.0; 2]; rendered.len()];
    daw_engine::Renderer::new(dry.plan()).render_offline(&mut dry_audio);
    assert!(
        rendered
            .iter()
            .zip(&dry_audio)
            .any(|(a, b)| (a[0] - b[0]).abs() > 0.01)
    );
    assert_eq!(fs::read(source).unwrap(), original);
    let missing = EffectInstance {
        id: daw_core::Id::new_v4(),
        unit: EffectSettings::Missing {
            type_id: "future.master".into(),
            state: serde_json::json!({"control": 7}),
        },
    };
    dry.project.master.effects.push(missing.clone());
    let future = fixture.0.join("future-master");
    dry.save(&future).unwrap();
    let restored = Session::open(&future).unwrap();
    assert_eq!(restored.project.master.effects, [missing]);
    assert!(
        restored
            .warnings
            .iter()
            .any(|warning| warning.contains("future.master on Master"))
    );
    let mut bypassed = vec![[0.0; 2]; dry_audio.len()];
    daw_engine::Renderer::new(restored.plan()).render_offline(&mut bypassed);
    assert_eq!(bypassed, dry_audio);
}

#[test]
fn limiter_save_open_rate_change_and_export_keep_the_ceiling_and_exact_frame_count() {
    use daw_core::{EffectInstance, EffectSettings, LimiterMode, LimiterRouting};
    let fixture = Fixture::new();
    let source = fixture.wav("limiter.wav", 48000, 2, 32, true);
    let original = fs::read(&source).unwrap();
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let mut effect = EffectInstance::limiter();
    let EffectSettings::Limiter(s) = &mut effect.unit else {
        unreachable!()
    };
    s.input_db = 24.0;
    s.ceiling_db = -6.0;
    s.lookahead_ms = 10.0;
    s.routing = LimiterRouting::MidSide;
    s.mode = LimiterMode::TruePeak;
    s.collapsed = true;
    session
        .project
        .edit(Edit::SetMasterEffects {
            effects: vec![effect.clone()],
            compact: false,
        })
        .unwrap();
    session.save(&fixture.0.join("limiter-first")).unwrap();
    let mut loaded = Session::open(&fixture.0.join("limiter-first")).unwrap();
    loaded.save(&fixture.0.join("limiter-second")).unwrap();
    let loaded = Session::open(&fixture.0.join("limiter-second")).unwrap();
    assert_eq!(loaded.project.master.effects, vec![effect.clone()]);
    for loaded in [
        loaded.clone(),
        loaded.with_audio_settings(96000, 128).unwrap(),
    ] {
        assert_eq!(loaded.project.master.effects, vec![effect.clone()]);
        let output = fixture
            .0
            .join(format!("limited-{}.wav", loaded.project.sample_rate_hz));
        let (_, exported) = assert_float_export_parity(&loaded, &output);
        assert_eq!(exported.len(), loaded.project.end() as usize * 2);
        assert!(
            exported
                .iter()
                .all(|v| v.is_finite() && v.abs() <= 10_f32.powf(-6.0 / 20.0))
        );
    }
    assert_eq!(fs::read(source).unwrap(), original);
}

#[test]
fn stretch_engine_switch_is_atomic_saved_and_cache_scoped() {
    use daw_core::StretchEngine;
    use std::sync::Arc;
    let fixture = Fixture::new();
    let source = fixture.wav("engine.wav", 48000, 2, 32, true);
    let original = fs::read(&source).unwrap();
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let clip = &mut session.project.tracks[0].clips[0];
    clip.stretch = daw_core::ClipStretch::new(2, 3);
    session.prepare_stretches().unwrap();
    let clip = session.project.tracks[0].clips[0].clone();
    let key = daw_media::ClipAudioKey::for_clip(&clip).unwrap();
    let mut integrated = session
        .with_processing_settings(48000, 512, StretchEngine::INTEGRATED)
        .unwrap();
    assert_eq!(session.project.stretch_engine, StretchEngine::RUBBER_BAND);
    assert_eq!(integrated.project.stretch_engine, StretchEngine::INTEGRATED);
    assert_eq!(
        format!("{:?}", session.project.tracks),
        format!("{:?}", integrated.project.tracks)
    );
    assert!(Arc::ptr_eq(
        &session.audio[&clip.asset_id].samples,
        &integrated.audio[&clip.asset_id].samples
    ));
    assert!(!Arc::ptr_eq(
        &session.stretched_audio[&key].samples,
        &integrated.stretched_audio[&key].samples
    ));
    let prepared = integrated.stretched_audio[&key].samples.clone();
    integrated.prepare_stretches().unwrap();
    assert!(Arc::ptr_eq(
        &prepared,
        &integrated.stretched_audio[&key].samples
    ));
    let mut first = vec![[0.0; 2]; 4800];
    integrated.plan().render(0, &mut first);
    integrated.save(&fixture.0.join("integrated")).unwrap();
    let reopened = Session::open(&fixture.0.join("integrated")).unwrap();
    assert_eq!(reopened.project.stretch_engine, StretchEngine::INTEGRATED);
    let mut rendered = vec![[0.0; 2]; 4800];
    reopened.plan().render(0, &mut rendered);
    assert_eq!(first, rendered);
    let back = integrated
        .with_processing_settings(48000, 512, StretchEngine::RUBBER_BAND)
        .unwrap();
    assert_eq!(
        *session.stretched_audio[&key].samples,
        *back.stretched_audio[&key].samples
    );
    // A changed source allocation invalidates even an otherwise identical cache key.
    integrated.audio.get_mut(&clip.asset_id).unwrap().samples = Arc::new(vec![[0.0; 2]; 4800]);
    assert!(integrated.audio_for_clip(&clip).is_none());
    assert!(integrated.plan().audio_for_clip(&clip).is_none());
    integrated.prepare_stretches().unwrap();
    assert!(
        integrated
            .audio_for_clip(&clip)
            .unwrap()
            .samples
            .iter()
            .all(|s| *s == [0.0; 2])
    );
    let before = format!("{:?}", session.project);
    assert!(
        session
            .with_processing_settings(
                48000,
                512,
                StretchEngine {
                    revision: StretchEngine::INTEGRATED.revision + 1,
                    ..StretchEngine::INTEGRATED
                }
            )
            .is_err()
    );
    assert_eq!(format!("{:?}", session.project), before);
    assert_eq!(fs::read(source).unwrap(), original);
}

#[test]
fn cancelled_engine_preparation_retains_all_original_buffers() {
    use std::cell::Cell;
    let fixture = Fixture::new();
    let source = fixture.wav("cancel.wav", 48000, 2, 32, true);
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    session.project.tracks[0].clips[0].stretch = daw_core::ClipStretch::new(2, 3);
    session.prepare_stretches().unwrap();
    let clip = session.project.tracks[0].clips[0].clone();
    let key = daw_media::ClipAudioKey::for_clip(&clip).unwrap();
    let buffer = session.stretched_audio[&key].samples.clone();
    let calls = Cell::new(0);
    let result = session.with_processing_settings_cancellable(
        48000,
        512,
        daw_core::StretchEngine::INTEGRATED,
        &|| {
            calls.set(calls.get() + 1);
            calls.get() > 6
        },
    );
    assert!(result.is_err());
    assert_eq!(
        session.project.stretch_engine,
        daw_core::StretchEngine::RUBBER_BAND
    );
    assert!(std::sync::Arc::ptr_eq(
        &buffer,
        &session.stretched_audio[&key].samples
    ));
}

#[test]
fn modulation_visibility_survives_save_reopen_save_as_and_legacy_defaults() {
    use daw_core::{
        AmplitudeSettings, AutoFilterSettings, EffectInstance, EffectSettings,
        InstrumentLayerSettings,
    };
    let fixture = Fixture::new();
    let mut session = Session::default();
    session.project.add_midi_track().unwrap();
    let layers = &mut session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers;
    layers[0].amplitude.present = true;
    layers[0].amplitude.modulation_open = true;
    layers[0].amplitude.collapsed = true;
    layers.push(InstrumentLayerSettings::default());
    layers[1].amplitude.present = true;
    let mut open = EffectInstance::auto_filter();
    let EffectSettings::AutoFilter(settings) = &mut open.unit else {
        unreachable!()
    };
    settings.modulation_open = true;
    settings.collapsed = true;
    session.project.tracks[0].effects = vec![open.clone(), EffectInstance::auto_filter()];
    open.id = daw_core::Id::new_v4();
    session.project.master.effects.push(open);
    let first = fixture.0.join("modulation-first");
    session.save(&first).unwrap();
    let mut reopened = Session::open(&first).unwrap();
    let second = fixture.0.join("modulation-copy");
    reopened.save(&second).unwrap();
    let copied = Session::open(&second).unwrap();
    for loaded in [&reopened, &copied] {
        assert_eq!(
            loaded.project.tracks[0].instrument,
            session.project.tracks[0].instrument
        );
        assert_eq!(
            loaded.project.tracks[0].effects,
            session.project.tracks[0].effects
        );
        assert_eq!(
            loaded.project.master.effects,
            session.project.master.effects
        );
    }
    // Older unit payloads omit the presentation field and must start closed.
    let mut amplitude = serde_json::to_value(AmplitudeSettings::default()).unwrap();
    amplitude.as_object_mut().unwrap().remove("modulation_open");
    assert!(
        !serde_json::from_value::<AmplitudeSettings>(amplitude.clone())
            .unwrap()
            .modulation_open
    );
    amplitude["modulation_open"] = serde_json::Value::String("open".into());
    assert!(serde_json::from_value::<AmplitudeSettings>(amplitude).is_err());
    let mut filter = serde_json::to_value(AutoFilterSettings::default()).unwrap();
    filter.as_object_mut().unwrap().remove("modulation_open");
    assert!(
        !serde_json::from_value::<AutoFilterSettings>(filter.clone())
            .unwrap()
            .modulation_open
    );
    filter["modulation_open"] = serde_json::Value::Null;
    assert!(serde_json::from_value::<AutoFilterSettings>(filter).is_err());
}

#[test]
fn drive_modulation_round_trips_save_as_and_defaults_legacy_settings() {
    use daw_core::{
        EffectInstance, EffectSettings, EnvelopeMode, Modulation, ModulationParameter,
        ModulationSourceId,
    };
    let fixture = Fixture::new();
    let mut session = Session::default();
    session.project.add_midi_track().unwrap();
    let layer = &mut session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0];
    layer.envelopes[0].present = true;
    layer.envelopes[0].mode = EnvelopeMode::Retrigger;
    let source = ModulationSourceId {
        layer: layer.id,
        unit: layer.envelopes[0].id,
    };
    let mut effect = EffectInstance::drive();
    let EffectSettings::Drive(settings) = &mut effect.unit else {
        panic!()
    };
    settings.modulation_open = true;
    settings.modulations = ModulationParameter::DRIVE
        .into_iter()
        .map(|p| {
            let mut r = Modulation::new(p);
            r.source = Some(source);
            r.amount = -p.limit();
            r
        })
        .collect();
    let mut expected_routes = settings.modulations.clone();
    expected_routes[0].parameter = ModulationParameter::Level;
    let effect_id = effect.id;
    session.project.tracks[0].effects.push(effect);
    session.save(&fixture.0.join("drive-modulation")).unwrap();
    let mut reopened = Session::open(&fixture.0.join("drive-modulation")).unwrap();
    let migrated = &reopened.project.tracks[0].effects[0];
    assert_eq!(migrated.id, effect_id);
    let EffectSettings::DriveV2(settings) = &migrated.unit else {
        panic!("legacy Drive must load as the current Drive");
    };
    assert!(settings.modulation_open && !settings.color_enabled);
    assert_eq!(settings.modulations, expected_routes);
    reopened
        .save(&fixture.0.join("drive-modulation-copy"))
        .unwrap();
    let copied = Session::open(&fixture.0.join("drive-modulation-copy")).unwrap();
    assert_eq!(
        copied.project.tracks[0].effects,
        reopened.project.tracks[0].effects
    );
    let duplicate = daw_core::Id::new_v4();
    reopened
        .project
        .edit(daw_core::Edit::DuplicateTrack {
            track_id: reopened.project.tracks[0].id,
            new_track_id: duplicate,
        })
        .unwrap();
    assert_ne!(
        reopened.project.tracks[0].effects[0].id,
        reopened.project.tracks[1].effects[0].id
    );
    assert_eq!(
        reopened.project.tracks[0].effects[0].unit,
        reopened.project.tracks[1].effects[0].unit
    );
    reopened.project.validate().unwrap();
    let mut legacy = serde_json::to_value(daw_core::DriveSettings::default()).unwrap();
    legacy.as_object_mut().unwrap().remove("modulation_open");
    legacy.as_object_mut().unwrap().remove("modulations");
    let loaded: daw_core::DriveSettings = serde_json::from_value(legacy.clone()).unwrap();
    assert!(!loaded.modulation_open && loaded.modulations.is_empty() && loaded.valid());
    legacy["modulation_open"] = serde_json::Value::Null;
    assert!(serde_json::from_value::<daw_core::DriveSettings>(legacy).is_err());
}

#[test]
fn lfo_instances_connections_and_presentation_survive_save_as_duplication_and_rate_changes() {
    use daw_core::{
        EffectInstance, EffectSettings, LfoInstance, LfoPolarity, LfoRestart, Modulation,
        ModulationParameter, ModulationSourceId,
    };
    let f = Fixture::new();
    let mut session = Session::default();
    let track = session.project.add_midi_track().unwrap();
    let instrument = session.project.tracks[0].instrument.as_mut().unwrap();
    let layer = &mut instrument.layers[0];
    let mut lfo = LfoInstance {
        collapsed: true,
        enabled: false,
        ..Default::default()
    };
    lfo.settings.phase_degrees = -45.0;
    lfo.settings.polarity = LfoPolarity::Bipolar;
    lfo.settings.restart = LfoRestart::Legato;
    lfo.settings.smooth_ms = 17.0;
    lfo.settings.depth = 0.35;
    lfo.modulation_open = true;
    layer.envelopes[0].present = true;
    layer.envelopes[0].mode = daw_core::EnvelopeMode::Legato;
    for parameter in [ModulationParameter::LfoDepth, ModulationParameter::LfoRate] {
        lfo.modulations.push(Modulation {
            source: Some(ModulationSourceId {
                layer: layer.id,
                unit: layer.envelopes[0].id,
            }),
            amount: 0.5,
            ..Modulation::new(parameter)
        });
    }

    let source = ModulationSourceId {
        layer: layer.id,
        unit: lfo.id,
    };
    layer.lfos.push(lfo);
    layer.amplitude.install(false);
    let mut route = Modulation::new(ModulationParameter::Amplitude);
    route.source = Some(source);
    route.amount = 0.7;
    layer.amplitude.modulations.push(route);
    let mut effect = EffectInstance::auto_filter();
    let EffectSettings::AutoFilter(settings) = &mut effect.unit else {
        panic!()
    };
    let mut route = Modulation::new(ModulationParameter::Frequency);
    route.source = Some(source);
    route.amount = -2.0;
    settings.modulations.push(route);
    session.project.tracks[0].effects.push(effect);
    session.save(&f.0.join("lfo")).unwrap();
    let mut opened = Session::open(&f.0.join("lfo")).unwrap();
    opened.save(&f.0.join("lfo-copy")).unwrap();
    let mut copy = Session::open(&f.0.join("lfo-copy")).unwrap();
    assert_eq!(
        copy.project.tracks[0].instrument,
        session.project.tracks[0].instrument
    );
    assert_eq!(
        copy.project.tracks[0].effects,
        session.project.tracks[0].effects
    );
    copy.project
        .edit(Edit::DuplicateTrack {
            track_id: track,
            new_track_id: daw_core::Id::new_v4(),
        })
        .unwrap();
    copy.project.validate().unwrap();
    assert_eq!(
        copy.project.tracks[0].instrument,
        copy.project.tracks[1].instrument
    );
    let changed = copy.with_audio_settings(96000, 256).unwrap();
    assert_eq!(
        changed.project.tracks[0].instrument,
        copy.project.tracks[0].instrument
    );
}

#[test]
fn instrument_main_bus_and_shared_source_connections_survive_save_as_and_duplication() {
    use daw_core::{
        EnvelopeInstance, EnvelopeMode, LfoInstance, Modulation, ModulationParameter,
        ModulationSourceId,
    };
    let fixture = Fixture::new();
    let mut session = Session::default();
    let track = session.project.add_midi_track().unwrap();
    let instrument = session.project.tracks[0].instrument.as_mut().unwrap();
    instrument.main.gain_db = -8.0;
    instrument.main.pan = 0.3;
    instrument.main.collapsed = false;
    instrument.main.envelopes.push(EnvelopeInstance {
        mode: EnvelopeMode::Retrigger,
        ..Default::default()
    });
    instrument.main.lfos.push(LfoInstance::default());
    let mut route = Modulation::new(ModulationParameter::Amplitude);
    route.source = Some(ModulationSourceId {
        layer: instrument.main.id,
        unit: instrument.main.envelopes[0].id,
    });
    route.amount = 0.5;
    instrument.layers[0].amplitude.install(false);
    instrument.layers[0].amplitude.modulations.push(route);
    session.save(&fixture.0.join("main")).unwrap();
    let mut opened = Session::open(&fixture.0.join("main")).unwrap();
    assert_eq!(
        opened.project.tracks[0].instrument,
        session.project.tracks[0].instrument
    );
    opened.save(&fixture.0.join("main-copy")).unwrap();
    let mut copy = Session::open(&fixture.0.join("main-copy")).unwrap();
    copy.project
        .edit(Edit::DuplicateTrack {
            track_id: track,
            new_track_id: daw_core::Id::new_v4(),
        })
        .unwrap();
    assert_eq!(
        copy.project.tracks[0].instrument,
        copy.project.tracks[1].instrument
    );
    copy.project.validate().unwrap();
    let changed = copy.with_audio_settings(96000, 256).unwrap();
    assert_eq!(
        changed.project.tracks[0].instrument,
        copy.project.tracks[0].instrument
    );
}

#[test]
fn oscillator_pitch_and_gain_ids_routes_and_open_controls_survive_save_as_duplicate_and_rate_changes()
 {
    use daw_core::{
        LfoInstance, Modulation, ModulationParameter, ModulationSourceId, OscillatorSettings,
    };
    let f = Fixture::new();
    let mut session = Session::default();
    let track = session.project.add_midi_track().unwrap();
    let i = session.project.tracks[0].instrument.as_mut().unwrap();
    i.main.lfos.push(LfoInstance::default());
    let source = ModulationSourceId {
        layer: i.main.id,
        unit: i.main.lfos[0].id,
    };
    let l = &mut i.layers[0];
    l.oscillator_modulation_open = true;
    for amount in [0.25, -12.5] {
        let s = OscillatorSettings::default();
        let mut r = Modulation::new(ModulationParameter::Pitch);
        r.source = Some(source);
        r.target = Some(s.id);
        r.amount = amount;
        l.oscillators.push(s);
        l.oscillator_modulations.push(r);
        r.id = daw_core::Id::new_v4();
        r.parameter = ModulationParameter::OscillatorGain;
        l.oscillator_modulations.push(r);
    }
    session.save(&f.0.join("pitch")).unwrap();
    let mut opened = Session::open(&f.0.join("pitch")).unwrap();
    opened.save(&f.0.join("pitch-copy")).unwrap();
    let mut copy = Session::open(&f.0.join("pitch-copy")).unwrap();
    assert_eq!(
        copy.project.tracks[0].instrument,
        session.project.tracks[0].instrument
    );
    copy.project
        .edit(Edit::DuplicateTrack {
            track_id: track,
            new_track_id: daw_core::Id::new_v4(),
        })
        .unwrap();
    copy.project.validate().unwrap();
    assert_eq!(
        copy.project.tracks[0].instrument,
        copy.project.tracks[1].instrument
    );
    let changed = copy.with_audio_settings(96000, 256).unwrap();
    assert_eq!(
        changed.project.tracks[0].instrument,
        copy.project.tracks[0].instrument
    );
}

#[test]
fn transferred_components_keep_connections_and_audio_through_save_as_and_reopen() {
    use daw_core::{
        InstrumentComponent, InstrumentLayerSettings, LfoInstance, Modulation, ModulationParameter,
        ModulationSourceId, OscillatorSettings,
    };
    let f = Fixture::new();
    let mut session = Session::default();
    let track = session.project.add_midi_track().unwrap();
    let clip = session.project.add_midi_pattern(track, 0).unwrap();
    session
        .project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: daw_core::MidiPattern {
                length_ticks: 960,
                notes: vec![daw_core::MidiNote {
                    id: daw_core::Id::new_v4(),
                    start_tick: 0,
                    length_ticks: 960,
                    pitch: 57,
                    velocity: 100,
                }],
            },
        })
        .unwrap();
    session.project.tracks[0].clips[0].length_frames = 24_000;
    let i = session.project.tracks[0].instrument.as_mut().unwrap();
    i.layers.push(InstrumentLayerSettings::default());
    i.layers[0].amplitude = Default::default();
    i.layers[0].lfos.push(LfoInstance::default());
    let owners = [i.layers[0].id, i.layers[1].id, i.main.id];
    let lfo = i.layers[0].lfos[0].id;
    let osc = OscillatorSettings::default();
    let mut route = Modulation::new(ModulationParameter::Pitch);
    route.source = Some(ModulationSourceId {
        layer: owners[0],
        unit: lfo,
    });
    route.target = Some(osc.id);
    route.amount = 7.0;
    let oscillator_id = osc.id;
    let second = OscillatorSettings {
        gain_db: -18.0,
        ..Default::default()
    };
    let mut second_route = route;
    second_route.id = daw_core::Id::new_v4();
    second_route.target = Some(second.id);
    second_route.amount = -3.0;
    i.layers[0].oscillators.extend([osc, second]);
    i.layers[0]
        .oscillator_modulations
        .extend([route, second_route]);
    let mut original = vec![[0.0; 2]; 24_000];
    daw_engine::Renderer::new(session.plan()).render_offline(&mut original);
    assert!(original.iter().any(|s| s[0].abs() > 0.01));
    for (source, destination, component) in [
        (owners[0], owners[1], InstrumentComponent::Oscillators),
        (owners[0], owners[2], InstrumentComponent::Lfo(lfo)),
    ] {
        session
            .project
            .edit(Edit::TransferInstrumentComponent {
                track_id: track,
                source,
                destination,
                destination_index: None,
                component,
                duplicate: false,
            })
            .unwrap();
    }
    session
        .project
        .edit(Edit::TransferInstrumentComponent {
            track_id: track,
            source: owners[1],
            destination: owners[1],
            destination_index: Some(1),
            component: InstrumentComponent::Oscillator(oscillator_id),
            duplicate: false,
        })
        .unwrap();
    let mut instrument = session.project.tracks[0].instrument.clone().unwrap();
    instrument.layers[1].oscillator_modulations.reverse();
    session
        .project
        .edit(Edit::SetInstrument {
            track_id: track,
            instrument: Some(instrument),
        })
        .unwrap();
    let mut moved = vec![[0.0; 2]; 24_000];
    daw_engine::Renderer::new(session.plan()).render_offline(&mut moved);
    assert_eq!(moved, original);
    session.save(&f.0.join("transferred")).unwrap();
    let mut opened = Session::open(&f.0.join("transferred")).unwrap();
    opened.save(&f.0.join("transferred-copy")).unwrap();
    let copy = Session::open(&f.0.join("transferred-copy")).unwrap();
    assert_eq!(
        copy.project.tracks[0].instrument,
        session.project.tracks[0].instrument
    );
    let mut restored = vec![[0.0; 2]; 24_000];
    daw_engine::Renderer::new(copy.plan()).render_offline(&mut restored);
    assert_eq!(restored, moved);
    let settings = daw_media::ExportSettings {
        wav_codec: daw_media::WavCodec::Float32,
        ..Default::default()
    };
    let output = f.0.join("transferred.wav");
    copy.export_with_settings(&output, false, settings).unwrap();
    let samples = hound::WavReader::open(output)
        .unwrap()
        .samples::<f32>()
        .map(Result::unwrap)
        .collect::<Vec<_>>();
    assert_eq!(
        samples,
        moved
            .iter()
            .flat_map(|s| s.iter().copied())
            .collect::<Vec<_>>()
    );
}

#[test]
fn macro_strips_routing_and_presentation_survive_save_as_duplication_and_rate_changes() {
    use daw_core::*;
    let f = Fixture::new();
    let mut session = Session::default();
    let track = session.project.add_midi_track().unwrap();
    let i = session.project.tracks[0].instrument.as_mut().unwrap();
    i.layers[0].oscillators.clear();
    let module = &mut i.main.macro_module;
    module.add();
    module.add();
    module.enabled = false;
    module.collapsed = true;
    module.modulation_open = true;
    module.controls[0].settings.value = 0.63;
    module.controls[0].name = Some("Brightness".into());
    module.controls[1].name = Some("Movement".into());
    module.controls[1].enabled = false;
    let source = ModulationSourceId {
        layer: i.main.id,
        unit: module.controls[0].id,
    };
    let lfo = LfoInstance::default();
    module.modulations.push(Modulation {
        target: Some(module.controls[1].id),
        amount: -0.6,
        source: Some(ModulationSourceId {
            layer: i.layers[0].id,
            unit: lfo.id,
        }),
        ..Modulation::new(ModulationParameter::MacroValue)
    });
    i.layers[0].lfos.push(lfo);
    i.layers[0].amplitude.install(false);
    i.layers[0].amplitude.modulations.push(Modulation {
        source: Some(source),
        amount: 1.0,
        ..Modulation::new(ModulationParameter::Amplitude)
    });
    assert_eq!(
        i.layers[0].move_component(InstrumentComponent::Amplitude, 0),
        Some(true)
    );
    i.main.lfos.push(LfoInstance::default());
    assert_eq!(
        i.main.move_component(InstrumentComponent::Macros, 0),
        Some(true)
    );
    let owner = i.main.id;
    let units = [
        InstrumentComponent::Macros,
        InstrumentComponent::Lfo(i.main.lfos[0].id),
    ];
    let group = session
        .project
        .component_group_transfer(track, owner, owner, &units, 0, true)
        .unwrap();
    session.project.edit(group.edit).unwrap();
    session.save(&f.0.join("macro")).unwrap();
    let mut reopened = Session::open(&f.0.join("macro")).unwrap();
    reopened.save(&f.0.join("macro-copy")).unwrap();
    let mut copy = Session::open(&f.0.join("macro-copy")).unwrap();
    assert_eq!(
        copy.project.tracks[0].instrument,
        session.project.tracks[0].instrument
    );
    copy.project
        .edit(Edit::DuplicateTrack {
            track_id: track,
            new_track_id: Id::new_v4(),
        })
        .unwrap();
    let changed = copy.with_audio_settings(96_000, 256).unwrap();
    assert_eq!(
        changed.project.tracks[0].instrument,
        session.project.tracks[0].instrument
    );
    assert_eq!(
        changed.project.tracks[1].instrument,
        session.project.tracks[0].instrument
    );
    changed.project.validate().unwrap();
}

#[test]
fn effect_modulation_survives_save_as_duplication_and_processing_rate_changes() {
    use daw_core::{
        EffectInstance, EffectSettings, LfoInstance, Modulation, ModulationParameter,
        ModulationSourceId,
    };
    for kind in 0..10 {
        let fixture = Fixture::new();
        let mut session = Session::default();
        let track = session.project.add_midi_track().unwrap();
        let instrument = session.project.tracks[0].instrument.as_mut().unwrap();
        let lfo = LfoInstance::default();
        let source = ModulationSourceId {
            layer: instrument.main.id,
            unit: lfo.id,
        };
        instrument.main.lfos.push(lfo);
        let mut effect = [
            EffectInstance::equalizer,
            EffectInstance::compressor,
            EffectInstance::limiter,
            EffectInstance::ott,
            EffectInstance::direction_mixer,
            EffectInstance::stereo_spread,
            EffectInstance::bitcrusher,
            EffectInstance::saturator,
            EffectInstance::chorus,
            EffectInstance::transient_shaper,
        ][kind]();
        let (open, collapsed, routes) = match &mut effect.unit {
            EffectSettings::Eq3(s) => {
                (&mut s.modulation_open, &mut s.collapsed, &mut s.modulations)
            }
            EffectSettings::Compressor(s) => {
                (&mut s.modulation_open, &mut s.collapsed, &mut s.modulations)
            }
            EffectSettings::Limiter(s) => {
                (&mut s.modulation_open, &mut s.collapsed, &mut s.modulations)
            }
            EffectSettings::Saturator(s) => {
                (&mut s.modulation_open, &mut s.collapsed, &mut s.modulations)
            }
            EffectSettings::Bitcrusher(s) => {
                s.drive_db = 12.0;
                s.resolution_bits = 7;
                s.downsampling = 9;
                s.level_db = -6.0;
                s.dry_wet = 0.7;
                (&mut s.modulation_open, &mut s.collapsed, &mut s.modulations)
            }
            EffectSettings::TransientShaper(s) => {
                s.attack_db = 6.0;
                s.pump_db = 4.0;
                s.sustain_db = -2.0;
                s.speed = 0.62;
                s.clip_mode = daw_core::TransientShaperClipMode::Tube;
                (&mut s.modulation_open, &mut s.collapsed, &mut s.modulations)
            }
            EffectSettings::Chorus(s) => {
                s.delay_ms = 27.0;
                s.depth = 0.75;
                s.feedback = -0.2;
                s.rate_hz = 1.2;
                s.rate_mode = daw_core::LfoRateMode::Note;
                s.note_rate = daw_core::NoteRate(7);
                s.stereo_phase_degrees = -90.0;
                s.voices = 4;
                s.width = 1.5;
                s.level_db = -4.0;
                s.dry_wet = 0.6;
                (&mut s.modulation_open, &mut s.collapsed, &mut s.modulations)
            }
            EffectSettings::StereoSpread(s) => {
                s.lower_intensity = 0.2;
                s.upper_intensity = 0.8;
                s.lower_frequency_hz = 500.0;
                s.upper_frequency_hz = 12000.0;
                s.order = 11;
                (&mut s.modulation_open, &mut s.collapsed, &mut s.modulations)
            }
            EffectSettings::DirectionMixer(s) => {
                s.input = daw_core::DirectionMixerInput::MidSide;
                s.direction_degrees = 30.0;
                s.spread = 0.6;
                (&mut s.modulation_open, &mut s.collapsed, &mut s.modulations)
            }
            EffectSettings::Ott(s) => {
                (&mut s.modulation_open, &mut s.collapsed, &mut s.modulations)
            }
            _ => unreachable!(),
        };
        *open = true;
        *collapsed = true;
        *routes = [
            &ModulationParameter::EQUALIZER[..],
            &ModulationParameter::COMPRESSOR[..],
            &ModulationParameter::LIMITER[..],
            &ModulationParameter::OTT[..],
            &ModulationParameter::DIRECTION_MIXER[..],
            &ModulationParameter::STEREO_SPREAD[..],
            &ModulationParameter::BITCRUSHER[..],
            &ModulationParameter::SATURATOR[..],
            &ModulationParameter::CHORUS[..],
            &ModulationParameter::TRANSIENT_SHAPER[..],
        ][kind]
            .iter()
            .copied()
            .map(|parameter| Modulation {
                source: Some(source),
                amount: -parameter.limit() * 0.5,
                ..Modulation::new(parameter)
            })
            .collect();
        session.project.tracks[0].effects.push(effect.clone());
        session.save(&fixture.0.join("effect-modulation")).unwrap();
        let mut reopened = Session::open(&fixture.0.join("effect-modulation")).unwrap();
        reopened
            .save(&fixture.0.join("effect-modulation-copy"))
            .unwrap();
        let mut copied = Session::open(&fixture.0.join("effect-modulation-copy")).unwrap();
        assert_eq!(copied.project.tracks[0].effects, vec![effect.clone()]);
        copied
            .project
            .edit(daw_core::Edit::DuplicateTrack {
                track_id: track,
                new_track_id: daw_core::Id::new_v4(),
            })
            .unwrap();
        copied.project.validate().unwrap();
        assert_eq!(copied.project.tracks[1].effects[0].unit, effect.unit);
        assert_ne!(copied.project.tracks[1].effects[0].id, effect.id);
        for rate in [44100, 48000, 88200, 96000, 176400, 192000] {
            let changed = copied.with_audio_settings(rate, 256).unwrap();
            changed.project.validate().unwrap();
            for index in 0..2 {
                assert_eq!(
                    changed.project.tracks[index].effects,
                    copied.project.tracks[index].effects
                );
            }
        }
    }
}

#[test]
fn sampler_files_regions_durations_and_root_metadata_survive_storage_and_rate_changes() {
    use daw_core::{SamplerMode, SamplerSettings, SamplerTrigger};
    let fixture = Fixture::new();
    let path = fixture.wav("sampler.wav", 48000, 2, 16, false);
    let mut session = Session::default();
    let track = session.project.add_midi_track().unwrap();
    let layer = &mut session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0];
    layer.oscillators.clear();
    layer.sampler = Some(SamplerSettings::default());
    let owner = layer.id;
    session = session.with_sampler_file(track, owner, &path).unwrap();
    let id = session.project.tracks[0]
        .instrument
        .as_ref()
        .unwrap()
        .layers[0]
        .sampler
        .as_ref()
        .unwrap()
        .id;
    assert_eq!(session.audio[&id].samples.len(), 4800);
    assert!(session.project.tracks[0].clips.is_empty());
    let before = serde_json::to_value(&session.project).unwrap();
    assert!(
        session
            .with_sampler_file(track, owner, &fixture.0.join("missing.wav"))
            .is_err()
    );
    assert_eq!(serde_json::to_value(&session.project).unwrap(), before);
    let mut instrument = session.project.tracks[0].instrument.clone().unwrap();
    instrument.main.lfos.push(daw_core::LfoInstance::default());
    let mut route = daw_core::Modulation::new(daw_core::ModulationParameter::SamplerGain);
    route.source = Some(daw_core::ModulationSourceId {
        layer: instrument.main.id,
        unit: instrument.main.lfos[0].id,
    });
    route.amount = -12.0;
    let s = instrument.layers[0].sampler.as_mut().unwrap();
    s.start_frame = 1200;
    s.end_frame = 3600;
    s.mode = SamplerMode::Time;
    s.time_ms = 100.0;
    s.root_note = 61;
    s.trigger = SamplerTrigger::Gate;
    s.collapsed = true;
    s.modulation_open = true;
    s.modulations.push(route);
    session = session
        .with_edit(Edit::SetInstrument {
            track_id: track,
            instrument: Some(instrument),
        })
        .unwrap();
    assert_eq!(session.audio[&id].samples.len(), 4800);
    session.save(&fixture.0.join("sampler-project")).unwrap();
    let mut reopened = Session::open(&fixture.0.join("sampler-project")).unwrap();
    reopened.save(&fixture.0.join("sampler-copy")).unwrap();
    let copied = Session::open(&fixture.0.join("sampler-copy")).unwrap();
    assert_eq!(
        copied.project.tracks[0].instrument,
        session.project.tracks[0].instrument
    );
    for rate in daw_core::SAMPLE_RATES {
        let changed = copied.with_audio_settings(rate, 256).unwrap();
        let s = changed.project.tracks[0]
            .instrument
            .as_ref()
            .unwrap()
            .layers[0]
            .sampler
            .as_ref()
            .unwrap();
        assert_eq!(s.root_note, 61);
        assert_eq!(s.start_frame, (f64::from(rate) / 40.0).round() as u64);
        assert_eq!(changed.audio[&id].samples.len(), rate as usize / 10);
        assert_eq!(s.trigger, SamplerTrigger::Gate);
        assert!(s.modulation_open);
        assert_eq!(s.modulations, vec![route]);
    }
    let mut instrument = copied.project.tracks[0].instrument.clone().unwrap();
    let s = instrument.layers[0].sampler.as_mut().unwrap();
    s.mode = SamplerMode::Bars;
    s.start_frame = 0;
    s.end_frame = 48000;
    s.input.as_mut().unwrap().length_frames = 48000;
    s.input.as_mut().unwrap().repeat = Some(daw_core::ClipLoop {
        length_frames: 4800,
        phase_frame: 0,
    });
    s.bars = 1;
    let bars = copied
        .with_edit(Edit::SetInstrument {
            track_id: track,
            instrument: Some(instrument),
        })
        .unwrap();
    let slower = bars.with_edit(Edit::SetTempo { bpm: 60.0 }).unwrap();
    assert_eq!(
        slower.audio[&id].samples.len(),
        bars.audio[&id].samples.len() * 2
    );
    let mut invalid = bars.project.tracks[0].instrument.clone().unwrap();
    invalid.layers[0].sampler.as_mut().unwrap().bars = 100;
    assert!(
        bars.with_edit(Edit::SetInstrument {
            track_id: track,
            instrument: Some(invalid)
        })
        .is_err()
    );
    fs::remove_file(&path).unwrap();
    let missing = Session::open(&fixture.0.join("sampler-copy")).unwrap();
    assert!(!missing.audio.contains_key(&id));
    assert!(!missing.warnings.is_empty());
}

#[test]
fn duplicated_layers_preserve_modulated_audio_samples_and_saved_routes() {
    use daw_core::*;
    for sampler in [false, true] {
        let fixture = Fixture::new();
        let path = fixture.wav("source.wav", 48000, 2, 16, false);
        let source_bytes = fs::read(&path).unwrap();
        let mut session = Session::default();
        let track = session.project.add_midi_track().unwrap();
        if sampler {
            let layer = &mut session.project.tracks[0]
                .instrument
                .as_mut()
                .unwrap()
                .layers[0];
            layer.oscillators.clear();
            layer.sampler = Some(SamplerSettings::default());
            let id = layer.id;
            session = session.with_sampler_file(track, id, &path).unwrap();
        } else {
            session.project.tracks[0].instrument = Some(OscillatorSettings::default().into());
        }
        let clip = session.project.add_midi_pattern(track, 0).unwrap();
        session
            .project
            .edit(Edit::ReplaceMidiPattern {
                clip_id: clip,
                pattern: MidiPattern {
                    length_ticks: 960,
                    notes: vec![MidiNote {
                        id: Id::new_v4(),
                        start_tick: 0,
                        length_ticks: 960,
                        pitch: if sampler { 72 } else { 60 },
                        velocity: 100,
                    }],
                },
            })
            .unwrap();
        let mut instrument = session.project.tracks[0].instrument.clone().unwrap();
        let layer = &mut instrument.layers[0];
        layer.amplitude = Default::default();
        layer.install_amplitude_envelope();
        layer.macro_module.add();
        layer.macro_module.controls[0].settings.value = 0.4;
        let source = ModulationSourceId {
            layer: layer.id,
            unit: layer.macro_module.controls[0].id,
        };
        let mut route = Modulation::new(if sampler {
            ModulationParameter::SamplerGain
        } else {
            ModulationParameter::OscillatorGain
        });
        route.source = Some(source);
        route.amount = -6.0;
        if let Some(s) = &mut layer.sampler {
            s.modulations.push(route);
        } else {
            route.target = Some(layer.oscillators[0].id);
            layer.oscillator_modulations.push(route);
        }
        let mut effect = EffectInstance::auto_filter();
        let EffectSettings::AutoFilter(s) = &mut effect.unit else {
            unreachable!()
        };
        let mut route = Modulation::new(ModulationParameter::Level);
        route.source = Some(source);
        route.amount = -3.0;
        s.modulations.push(route);
        layer.effects.push(effect);
        session = session
            .with_edit(Edit::SetInstrument {
                track_id: track,
                instrument: Some(instrument),
            })
            .unwrap();
        let original = session.project.tracks[0].instrument.clone().unwrap();
        let mut reference = vec![[0.0; 2]; 4096];
        daw_engine::Renderer::new(session.plan()).render_offline(&mut reference);
        assert!(reference.iter().flatten().any(|v| v.abs() > 1e-5));
        let mut duplicate = original.clone();
        duplicate.layers.push(original.layers[0].duplicate());
        let copied_id = duplicate.layers[1].id;
        let mut doubled = session
            .with_edit(Edit::SetInstrument {
                track_id: track,
                instrument: Some(duplicate),
            })
            .unwrap();
        assert_eq!(doubled.project.assets, session.project.assets);
        let mut rendered = reference.clone();
        daw_engine::Renderer::new(doubled.plan()).render_offline(&mut rendered);
        for (a, b) in rendered.iter().flatten().zip(reference.iter().flatten()) {
            assert!(
                (a - 2.0 * b).abs() < 1e-6,
                "sampler={sampler}: {a} != 2 * {b}"
            );
        }
        let mut only_copy = doubled.project.tracks[0].instrument.clone().unwrap();
        only_copy.layers.retain(|l| l.id == copied_id);
        let isolated = doubled
            .with_edit(Edit::SetInstrument {
                track_id: track,
                instrument: Some(only_copy),
            })
            .unwrap();
        daw_engine::Renderer::new(isolated.plan()).render_offline(&mut rendered);
        assert_eq!(rendered, reference);
        doubled.save(&fixture.0.join("copied-layers")).unwrap();
        let loaded = Session::open(&fixture.0.join("copied-layers")).unwrap();
        assert_eq!(
            loaded.project.tracks[0].instrument,
            doubled.project.tracks[0].instrument
        );
        let mut restored = rendered;
        daw_engine::Renderer::new(loaded.plan()).render_offline(&mut restored);
        for (a, b) in restored.iter().flatten().zip(reference.iter().flatten()) {
            assert!((a - 2.0 * b).abs() < 1e-6);
        }
        assert_eq!(fs::read(&path).unwrap(), source_bytes);
    }
}

#[test]
fn sampler_clip_assignment_reuses_trim_repeat_and_stretch_mapping_without_changing_arrangement() {
    let fixture = Fixture::new();
    let path = fixture.wav("region.wav", 48000, 2, 16, false);
    let mut session = Session::default();
    let audio_track = session.project.add_track().unwrap();
    let clip_id = session.import(&path, Some(audio_track), 0).unwrap();
    let track = session.project.add_midi_track().unwrap();
    let layer = &mut session.project.tracks[1]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0];
    layer.oscillators.clear();
    layer.sampler = Some(Default::default());
    let owner = layer.id;
    let mut clip = session.project.tracks[0].clips[0].clone();
    clip.source_offset_frame = 480;
    clip.length_frames = 6000;
    clip.repeat = Some(ClipLoop {
        length_frames: 2400,
        phase_frame: 300,
    });
    clip.stretch = daw_core::ClipStretch::new(1, 2);
    session.prepare_stretches().unwrap();
    // Assigning a stretched dropped clip prepares its shared source cache as part of the job.
    let assigned = session.with_sampler_clip(track, owner, &clip).unwrap();
    let s = assigned.project.tracks[1]
        .instrument
        .as_ref()
        .unwrap()
        .layers[0]
        .sampler
        .as_ref()
        .unwrap();
    let source = assigned.audio_for_clip(&clip).unwrap();
    for local in [0, 1000, 2300, 4900, 5999] {
        assert_eq!(
            assigned.audio[&s.id].samples[local],
            source.samples[clip.source_frame(local as u64) as usize]
        );
    }
    assert_eq!(assigned.project.tracks[0].clips[0].id, clip_id);
    assert_eq!(assigned.project.tracks[0].clips[0].length_frames, 4800);
    assert_eq!(assigned.project.assets.len(), session.project.assets.len());
}

#[test]
fn decoded_sources_share_storage_without_sharing_asset_identity_and_refresh_on_replacement() {
    let f = Fixture::new();
    let source = f.wav("shared.wav", 48_000, 2, 16, false);
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    session.import(&source, None, 10_000).unwrap();
    let ids: Vec<_> = session.project.assets.iter().map(|a| a.id).collect();
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    assert!(std::sync::Arc::ptr_eq(
        &session.audio[&ids[0]].samples,
        &session.audio[&ids[1]].samples
    ));
    session.save(&f.0).unwrap();
    let opened = Session::open(&f.0).unwrap();
    assert!(std::sync::Arc::ptr_eq(
        &opened.audio[&ids[0]].samples,
        &opened.audio[&ids[1]].samples
    ));
    // Different header/data length invalidates the source revision even on coarse timestamp filesystems.
    f.wav("shared.wav", 96_000, 2, 24, false);
    let replaced = Session::open(&f.0).unwrap();
    assert!(!std::sync::Arc::ptr_eq(
        &opened.audio[&ids[0]].samples,
        &replaced.audio[&ids[0]].samples
    ));
    assert_eq!(replaced.audio[&ids[0]].metadata.sample_rate_hz, 96_000);
    assert!(daw_media::decode_wav_cached(&source, 48_000, &|| true).is_err());
    let before = session.project.clone();
    assert!(
        session
            .with_processing_settings_cancellable(
                96_000,
                512,
                session.project.stretch_engine,
                &|| true
            )
            .is_err()
    );
    assert_eq!(
        serde_json::to_value(&session.project).unwrap(),
        serde_json::to_value(&before).unwrap()
    );
}

#[test]
fn layer_effects_keep_audio_routes_and_missing_units_through_save_as() {
    use daw_core::*;
    let f = Fixture::new();
    let mut session = Session::default();
    let track = session.project.add_midi_track().unwrap();
    let clip = session.project.add_midi_pattern(track, 0).unwrap();
    session
        .project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: MidiPattern {
                length_ticks: 960,
                notes: vec![MidiNote {
                    id: Id::new_v4(),
                    start_tick: 0,
                    length_ticks: 960,
                    pitch: 69,
                    velocity: 100,
                }],
            },
        })
        .unwrap();
    let i = session.project.tracks[0].instrument.as_mut().unwrap();
    let layer = i.layers[0].id;
    i.layers[0].oscillators.push(OscillatorSettings::default());
    i.main.macro_module.add();
    i.main.macro_module.controls[0].settings.value = 0.5;
    let source = ModulationSourceId {
        layer: i.main.id,
        unit: i.main.macro_module.controls[0].id,
    };
    let mut effect = EffectInstance::drive();
    let EffectSettings::Drive(s) = &mut effect.unit else {
        unreachable!()
    };
    s.modulation_open = true;
    let mut route = Modulation::new(ModulationParameter::Volume);
    route.source = Some(source);
    route.amount = -12.0;
    s.modulations.push(route);
    i.main.effects.push(effect.duplicate());
    let missing = EffectInstance {
        id: Id::new_v4(),
        unit: EffectSettings::Missing {
            type_id: "test.future-effect".into(),
            state: serde_json::json!({"version":1,"setting":7}),
        },
    };
    session
        .project
        .edit(Edit::SetLayerEffects {
            track_id: track,
            layer_id: layer,
            effects: vec![effect, missing],
            compact: true,
        })
        .unwrap();
    let mut expected = vec![[0.0; 2]; 4096];
    daw_engine::Renderer::new(session.plan()).render_offline(&mut expected);
    session.save(&f.0.join("layers")).unwrap();
    let mut opened = Session::open(&f.0.join("layers")).unwrap();
    assert!(
        opened
            .warnings
            .iter()
            .any(|w| w.contains("test.future-effect"))
    );
    opened.save(&f.0.join("copy")).unwrap();
    let copy = Session::open(&f.0.join("copy")).unwrap();
    let mut instrument = session.project.tracks[0].instrument.clone().unwrap();
    let mut output_effects = std::mem::take(&mut instrument.main.effects);
    for effect in [&mut instrument.layers[0].effects[0], &mut output_effects[0]] {
        let mut routes = effect.unit.modulations().to_vec();
        routes[0].parameter = ModulationParameter::Level;
        effect.unit = EffectSettings::DriveV2(DriveV2Settings {
            modulation_open: true,
            modulations: routes,
            ..Default::default()
        });
    }
    assert_eq!(
        copy.project.tracks[0].instrument.as_ref(),
        Some(&instrument)
    );
    assert_eq!(copy.project.tracks[0].effects, output_effects);
    let mut restored = expected.clone();
    daw_engine::Renderer::new(copy.plan()).render_offline(&mut restored);
    assert_eq!(expected, restored);
    let output = f.0.join("layer-effects.wav");
    copy.export(&output, false).unwrap();
    assert!(output.is_file());
}

#[test]
fn envelope_input_routes_and_audio_survive_save_as_and_reopen() {
    use daw_core::*;
    let f = Fixture::new();
    let mut session = Session::default();
    let track = session.project.add_midi_track().unwrap();
    let clip = session.project.add_midi_pattern(track, 0).unwrap();
    session
        .project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: MidiPattern {
                length_ticks: 960,
                notes: vec![MidiNote {
                    id: Id::new_v4(),
                    start_tick: 0,
                    length_ticks: 960,
                    pitch: 69,
                    velocity: 100,
                }],
            },
        })
        .unwrap();
    let i = session.project.tracks[0].instrument.as_mut().unwrap();
    i.layers[0].oscillators.push(OscillatorSettings::default());
    i.main.macro_module.add();
    i.main.macro_module.controls[0].settings.value = 0.7;
    let source = ModulationSourceId {
        layer: i.main.id,
        unit: i.main.macro_module.controls[0].id,
    };
    let mut e = EnvelopeInstance {
        modulation_open: true,
        ..Default::default()
    };
    e.settings.timing = EnvelopeTiming::Note;
    e.settings.attack_note = 0.25;
    for parameter in [
        ModulationParameter::EnvelopeAttackNote,
        ModulationParameter::EnvelopeSustain,
        ModulationParameter::EnvelopeReleaseCurve,
    ] {
        let mut r = Modulation::new(parameter);
        r.source = Some(source);
        r.amount = 0.2;
        e.modulations.push(r);
    }
    let mut output = Modulation::new(ModulationParameter::Amplitude);
    output.source = Some(ModulationSourceId {
        layer: i.layers[0].id,
        unit: e.id,
    });
    output.amount = 1.0;
    i.layers[0].amplitude.install(false);
    i.layers[0].amplitude.modulations.push(output);
    i.layers[0].envelopes.push(e);
    session.project.validate().unwrap();
    let mut expected = vec![[0.0; 2]; 4096];
    daw_engine::Renderer::new(session.plan()).render_offline(&mut expected);
    session.save(&f.0.join("envelope-inputs")).unwrap();
    let mut reopened = Session::open(&f.0.join("envelope-inputs")).unwrap();
    reopened.save(&f.0.join("copy")).unwrap();
    let copy = Session::open(&f.0.join("copy")).unwrap();
    assert_eq!(
        session.project.tracks[0].instrument,
        copy.project.tracks[0].instrument
    );
    let mut restored = expected.clone();
    daw_engine::Renderer::new(copy.plan()).render_offline(&mut restored);
    assert_eq!(restored, expected);
}

#[test]
fn undo_history_restores_prepared_audio_across_import_stretch_rate_and_save_as() {
    use daw_project::SessionHistory;
    use std::sync::Arc;
    let f = Fixture::new();
    let source = f.wav("undo.wav", 48000, 2, 16, false);
    let original_bytes = fs::read(&source).unwrap();
    let mut session = Session::default();
    let mut history = SessionHistory::new(&session, true).unwrap();
    session.import(&source, None, 0).unwrap();
    history.record(&session).unwrap();
    let imported = session.clone();
    let clip = imported.project.tracks[0].clips[0].clone();
    session.project.tracks[0].clips[0].stretch = daw_core::ClipStretch::new(1, 2);
    session.prepare_stretches().unwrap();
    history.record(&session).unwrap();
    let stretched = session.clone();
    session = session.with_audio_settings(96000, 128).unwrap();
    history.record(&session).unwrap();
    let changed_rate = session.clone();
    session.save(&f.0.join("new-location")).unwrap();
    history.mark_saved(&session).unwrap();
    let folder = session.folder.clone();
    assert_eq!(fs::read(&source).unwrap(), original_bytes);
    fs::remove_file(&source).unwrap();
    // No source access or re-preparation is needed to restore any retained state.
    session.project.transport.playhead_frame = 9600;
    session = history.undo(&session).unwrap();
    assert_eq!(session.folder, folder);
    assert_eq!(session.project.sample_rate_hz, 48000);
    assert_eq!(session.project.transport.playhead_frame, 4800);
    assert!(Arc::ptr_eq(
        &session.audio[&clip.asset_id].samples,
        &imported.audio[&clip.asset_id].samples
    ));
    let mut actual = vec![[0.0; 2]; 4800];
    let mut expected = actual.clone();
    session.plan().render(0, &mut actual);
    stretched.plan().render(0, &mut expected);
    assert_eq!(actual, expected);
    session = history.undo(&session).unwrap();
    assert_eq!(session.project.tracks, imported.project.tracks);
    session = history.undo(&session).unwrap();
    assert!(session.project.assets.is_empty() && session.project.tracks.is_empty());
    for _ in 0..3 {
        session = history.redo(&session).unwrap();
    }
    assert_eq!(session.project.tracks, changed_rate.project.tracks);
    assert_eq!(session.project.sample_rate_hz, 96000);
    assert_eq!(
        session.source_path(&session.project.assets[0]).unwrap(),
        source
    );
    assert!(history.is_saved());
    session.save(&folder.unwrap()).unwrap();
    let reopened = Session::open(session.folder.as_ref().unwrap()).unwrap();
    assert_eq!(reopened.project.tracks, session.project.tracks);
}

#[test]
fn group_buses_roundtrip_audio_effects_collapse_and_undo_without_changing_sources() {
    use daw_core::{EffectInstance, Id};
    let f = Fixture::new();
    let source = f.wav("group-source.wav", 48_000, 2, 24, false);
    let bytes = fs::read(&source).unwrap();
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let child = session.project.tracks[0].id;
    let mut history = daw_project::SessionHistory::new(&session, true).unwrap();
    let group = Id::new_v4();
    session
        .project
        .edit(Edit::GroupTracks {
            track_ids: vec![child],
            group_id: group,
            name: "Bus".into(),
        })
        .unwrap();
    session
        .project
        .edit(Edit::SetEffects {
            track_id: group,
            effects: vec![EffectInstance::drive_v2(), EffectInstance::limiter()],
            compact: false,
        })
        .unwrap();
    session
        .project
        .edit(Edit::SetGroupCollapsed {
            track_id: group,
            collapsed: true,
        })
        .unwrap();
    session.project.tracks[0].gain_db = -6.0;
    history.record(&session).unwrap();
    let prepared = session.plan();
    session.save(&f.0.join("group-project")).unwrap();
    let reopened = Session::open(&f.0.join("group-project")).unwrap();
    assert_eq!(session.project, reopened.project);
    let mut before = vec![[0.0; 2]; 4096];
    let mut after = before.clone();
    prepared.render(0, &mut before);
    reopened.plan().render(0, &mut after);
    assert_eq!(before, after);
    assert_eq!(history.undo(&session).unwrap().project.tracks.len(), 1);
    assert_eq!(
        history.redo(&session).unwrap().project.tracks[1].group_id,
        Some(group)
    );
    assert_eq!(fs::read(&source).unwrap(), bytes);
}

#[test]
fn integrated_legacy_revisions_upgrade_and_rebuild_without_writing_on_open() {
    use daw_core::{ClipStretch, StretchEngine};
    let fixture = Fixture::new();
    let source = fixture.wav("upgrade.wav", 48000, 2, 32, true);
    let source_bytes = fs::read(&source).unwrap();
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    session.project.stretch_engine = StretchEngine::INTEGRATED;
    session.project.tracks[0].clips[0].stretch = ClipStretch::new(17, 20);
    session.project.tracks[0].clips[0].transpose = 6;
    session.prepare_stretches().unwrap();
    let folder = fixture.0.join("project");
    session.save(&folder).unwrap();
    let path = folder.join("project.json");
    let mut saved: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    for revision in [2, 3, 4, 5, 6, 7] {
        saved["stretch_engine"]["revision"] = serde_json::json!(revision);
        let original = serde_json::to_vec_pretty(&saved).unwrap();
        fs::write(&path, &original).unwrap();
        let mut opened = Session::open(&folder).unwrap();
        assert_eq!(opened.project.stretch_engine, StretchEngine::INTEGRATED);
        assert!(
            opened
                .warnings
                .iter()
                .any(|w| w.contains(&format!("upgraded from revision {revision} to 8")))
        );
        assert_eq!(fs::read(&path).unwrap(), original);
        let clip = &opened.project.tracks[0].clips[0];
        assert_eq!(
            opened.audio_for_clip(clip).unwrap().samples,
            session.audio_for_clip(clip).unwrap().samples
        );
        opened.save(&folder).unwrap();
        assert!(
            !Session::open(&folder)
                .unwrap()
                .warnings
                .iter()
                .any(|w| w.contains("upgraded"))
        );
    }
    for revision in [0, 1, 9] {
        saved["stretch_engine"]["revision"] = serde_json::json!(revision);
        fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
        assert!(Session::open(&folder).is_err());
    }
    assert_eq!(fs::read(source).unwrap(), source_bytes);
}

#[test]
fn copied_layer_groups_keep_cross_layer_modulation_audio_and_round_trip() {
    use daw_core::*;
    let fixture = Fixture::new();
    let mut session = Session::default();
    let track = session.project.add_midi_track().unwrap();
    let clip = session.project.add_midi_pattern(track, 0).unwrap();
    session
        .project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: MidiPattern {
                length_ticks: 960,
                notes: vec![MidiNote {
                    id: Id::new_v4(),
                    start_tick: 0,
                    length_ticks: 960,
                    pitch: 60,
                    velocity: 100,
                }],
            },
        })
        .unwrap();
    let mut instrument: InstrumentSettings = OscillatorSettings::default().into();
    instrument.layers.push(InstrumentLayerSettings::default());
    instrument.layers[1].oscillators.push(OscillatorSettings {
        transpose: -12,
        ..Default::default()
    });
    for (index, layer) in instrument.layers.iter_mut().enumerate() {
        layer.install_amplitude_envelope();
        layer.macro_module.add();
        layer.macro_module.controls[0].settings.value = 0.3 + index as f32 * 0.2;
    }
    for index in 0..2 {
        let other = &instrument.layers[1 - index];
        let source = ModulationSourceId {
            layer: other.id,
            unit: other.macro_module.controls[0].id,
        };
        let layer = &mut instrument.layers[index];
        let mut route = Modulation::new(ModulationParameter::OscillatorGain);
        route.source = Some(source);
        route.target = Some(layer.oscillators[0].id);
        route.amount = -12.0;
        layer.oscillator_modulations.push(route);
        let mut effect = EffectInstance::auto_filter();
        let EffectSettings::AutoFilter(settings) = &mut effect.unit else {
            unreachable!()
        };
        let mut route = Modulation::new(ModulationParameter::Level);
        route.source = Some(source);
        route.amount = -6.0;
        settings.modulations.push(route);
        layer.effects.push(effect);
    }
    session = session
        .with_edit(Edit::SetInstrument {
            track_id: track,
            instrument: Some(instrument.clone()),
        })
        .unwrap();
    let mut reference = vec![[0.0; 2]; 4096];
    daw_engine::Renderer::new(session.plan()).render_offline(&mut reference);
    assert!(reference.iter().flatten().any(|v| v.abs() > 1e-5));
    let mut reordered = instrument.clone();
    reordered.layers.reverse();
    let moved = session
        .with_edit(Edit::SetInstrument {
            track_id: track,
            instrument: Some(reordered),
        })
        .unwrap();
    let mut rendered = reference.clone();
    daw_engine::Renderer::new(moved.plan()).render_offline(&mut rendered);
    assert_eq!(rendered, reference);
    let copies =
        InstrumentLayerSettings::duplicate_group(&instrument.layers.iter().collect::<Vec<_>>());
    let copied_ids: Vec<_> = copies.iter().map(|l| l.id).collect();
    instrument.layers.extend(copies);
    let doubled = session
        .with_edit(Edit::SetInstrument {
            track_id: track,
            instrument: Some(instrument.clone()),
        })
        .unwrap();
    daw_engine::Renderer::new(doubled.plan()).render_offline(&mut rendered);
    for (a, b) in rendered.iter().flatten().zip(reference.iter().flatten()) {
        assert!((a - 2.0 * b).abs() < 1e-6);
    }
    instrument.layers.retain(|l| copied_ids.contains(&l.id));
    let mut isolated = doubled
        .with_edit(Edit::SetInstrument {
            track_id: track,
            instrument: Some(instrument),
        })
        .unwrap();
    daw_engine::Renderer::new(isolated.plan()).render_offline(&mut rendered);
    for (a, b) in rendered.iter().flatten().zip(reference.iter().flatten()) {
        assert!((a - b).abs() < 1e-6);
    }
    isolated.save(&fixture.0.join("copied-group")).unwrap();
    let loaded = Session::open(&fixture.0.join("copied-group")).unwrap();
    daw_engine::Renderer::new(loaded.plan()).render_offline(&mut rendered);
    for (a, b) in rendered.iter().flatten().zip(reference.iter().flatten()) {
        assert!((a - b).abs() < 1e-6);
    }
}

#[test]
fn compressed_clip_import_reopen_rate_change_and_export_preserve_sources() {
    let f = Fixture::new();
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../media/tests/fixtures");
    let mut session = Session::default();
    let mut originals = Vec::new();
    for extension in ["mp3", "aac", "m4a", "opus"] {
        let source = f.0.join(format!("source.{extension}"));
        fs::copy(fixtures.join(format!("tone-2.{extension}")), &source).unwrap();
        let bytes = fs::read(&source).unwrap();
        session.import(&source, None, 0).unwrap();
        originals.push((source, bytes));
    }
    assert_eq!(session.project.tracks.len(), 4);
    session.project.validate().unwrap();
    let before = session.project.clone();
    let folder = f.0.join("compressed-project");
    session.save(&folder).unwrap();
    let loaded = Session::open(&folder).unwrap();
    assert!(loaded.warnings.is_empty());
    assert_eq!(loaded.project.assets.len(), 4);
    for asset in &before.assets {
        assert_eq!(
            *session.audio[&asset.id].samples,
            *loaded.audio[&asset.id].samples
        );
        assert_eq!(loaded.audio[&asset.id].metadata.bits_per_sample, 0);
    }
    let changed = loaded.with_audio_settings(96_000, 256).unwrap();
    for asset in &changed.project.assets {
        assert_eq!(changed.audio[&asset.id].sample_rate_hz, 96_000);
    }
    changed
        .export(&f.0.join("compressed-mix.wav"), false)
        .unwrap();
    let invalid = f.0.join("broken.mp3");
    fs::write(&invalid, b"invalid mp3").unwrap();
    let before_failure = serde_json::to_value(&session.project).unwrap();
    assert!(session.import(&invalid, None, 0).is_err());
    assert_eq!(
        serde_json::to_value(&session.project).unwrap(),
        before_failure
    );
    let mut invalid_metadata = session.project.clone();
    invalid_metadata.assets[0].source_metadata.bits_per_sample = 16;
    assert!(invalid_metadata.validate().is_err());
    for (source, bytes) in originals {
        assert_eq!(fs::read(source).unwrap(), bytes);
    }
}

#[test]
fn aac_export_reuses_atomic_publication_progress_and_source_protection() {
    use daw_media::{ExportFormat, ExportSettings};
    let fixture = Fixture::new();
    let source = fixture.wav("aac-source.wav", 96_000, 2, 16, false);
    let original = fs::read(&source).unwrap();
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    session = session.with_audio_settings(96_000, 32).unwrap();
    let settings = ExportSettings {
        format: ExportFormat::Aac,
        ..Default::default()
    };
    let output = fixture.0.join("mix.aac");
    let mut events = Vec::new();
    session
        .export_with_progress(&output, false, settings, |frames, total| {
            events.push((frames, total))
        })
        .unwrap();
    assert_eq!(
        events.last(),
        Some(&(session.project.end(), session.project.end()))
    );
    let bytes = fs::read(&output).unwrap();
    assert!(
        session
            .export_with_settings(&output, false, settings)
            .is_err()
    );
    assert_eq!(fs::read(&output).unwrap(), bytes);
    assert!(
        session
            .export_with_settings(&source, true, settings)
            .is_err()
    );
    assert_eq!(fs::read(&source).unwrap(), original);
    session.project.buffer_size_frames = 4096;
    session
        .export_with_settings(&output, true, settings)
        .unwrap();
    assert_eq!(fs::read(&output).unwrap(), bytes);
    let audio = daw_media::decode_audio(&output).unwrap();
    assert_eq!(audio.metadata.sample_format, "aac");
    assert_eq!(audio.metadata.sample_rate_hz, 48_000);
    assert!(fs::read_dir(&fixture.0).unwrap().all(|e| {
        !e.unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with(".export-")
    }));
}

#[test]
fn filter_effects_survive_save_reopen_rate_changes_duplication_and_export() {
    let fixture = Fixture::new();
    let source = fixture.wav("filter-source.wav", 48_000, 2, 24, false);
    let original = fs::read(&source).unwrap();
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let audio_track = session.project.tracks[0].id;
    let mut effect = daw_core::EffectInstance::filter();
    let daw_core::EffectSettings::Filter(s) = &mut effect.unit else {
        unreachable!()
    };
    s.shape = daw_core::FilterShape::HighPass;
    s.frequency_hz = 1200.0;
    s.q = 1.2;
    s.dry_wet = 0.65;
    session
        .project
        .edit(Edit::SetEffects {
            track_id: audio_track,
            effects: vec![effect.clone()],
            compact: false,
        })
        .unwrap();
    session
        .project
        .master
        .effects
        .push(daw_core::EffectInstance::filter());
    session.project.add_midi_track().unwrap();
    let instrument = session.project.tracks[1].instrument.as_mut().unwrap();
    instrument.layers[0]
        .effects
        .push(daw_core::EffectInstance::filter());
    instrument
        .main
        .effects
        .push(daw_core::EffectInstance::filter());
    session.project.validate().unwrap();
    session.save(&fixture.0.join("filter-project")).unwrap();
    let mut loaded = Session::open(&fixture.0.join("filter-project")).unwrap();
    assert!(loaded.warnings.is_empty());
    assert_eq!(loaded.project.tracks[0].effects[0], effect);
    assert!(matches!(
        loaded.project.master.effects[0].unit,
        daw_core::EffectSettings::Filter(_)
    ));
    assert!(matches!(
        loaded.project.tracks[1].instrument.as_ref().unwrap().layers[0].effects[0].unit,
        daw_core::EffectSettings::Filter(_)
    ));
    assert!(matches!(
        loaded.project.tracks[1].effects[0].unit,
        daw_core::EffectSettings::Filter(_)
    ));
    assert!(
        loaded.project.tracks[1]
            .instrument
            .as_ref()
            .unwrap()
            .main
            .effects
            .is_empty()
    );
    let output = fixture.0.join("filter-mix.wav");
    let settings = daw_media::ExportSettings {
        wav_codec: daw_media::WavCodec::Float32,
        ..Default::default()
    };
    loaded
        .export_with_settings(&output, false, settings)
        .unwrap();
    let mut expected = vec![[0.0; 2]; loaded.project.end() as usize];
    loaded.plan().render(0, &mut expected);
    assert_eq!(*daw_media::decode_wav(&output).unwrap().samples, expected);
    let changed = loaded.with_audio_settings(96_000, 128).unwrap();
    assert_eq!(changed.project.tracks[0].effects[0], effect);
    loaded
        .project
        .edit(Edit::DuplicateTrack {
            track_id: audio_track,
            new_track_id: daw_core::Id::new_v4(),
        })
        .unwrap();
    assert_ne!(loaded.project.tracks[1].effects[0].id, effect.id);
    assert_eq!(loaded.project.tracks[1].effects[0].unit, effect.unit);
    assert_eq!(fs::read(source).unwrap(), original);
}

#[test]
fn per_track_midi_options_survive_save_reopen_save_as_and_legacy_loading() {
    use daw_core::{MidiOptions, MidiScale};
    let fixture = Fixture::new();
    let mut session = Session::default();
    let first = session.project.add_midi_track().unwrap();
    let second = session.project.add_midi_track().unwrap();
    let audio = session.project.add_track().unwrap();
    let first_options = MidiOptions {
        root: Some(9),
        scale: MidiScale::Minor,
        snap: true,
        ..Default::default()
    };
    // Preserve the selected scale and snap preference while Root is Off.
    let second_options = MidiOptions {
        root: None,
        scale: MidiScale::Blues,
        snap: true,
        ..Default::default()
    };
    session
        .project
        .edit(Edit::SetMidiOptions {
            track_id: first,
            options: first_options,
        })
        .unwrap();
    session
        .project
        .edit(Edit::SetMidiOptions {
            track_id: second,
            options: second_options,
        })
        .unwrap();
    session.save(&fixture.0).unwrap();
    let mut reopened = Session::open(&fixture.0).unwrap();
    assert_eq!(reopened.project.tracks[0].midi_options, first_options);
    assert_eq!(reopened.project.tracks[1].midi_options, second_options);
    assert_eq!(reopened.project.tracks[2].id, audio);
    assert_eq!(
        reopened.project.tracks[2].midi_options,
        MidiOptions::default()
    );
    let destination = fixture.0.join("copy");
    reopened.save(&destination).unwrap();
    let copy = Session::open(&destination).unwrap();
    assert_eq!(copy.project.tracks, reopened.project.tracks);
    let manifest = destination.join("project.json");
    let mut legacy: serde_json::Value =
        serde_json::from_slice(&fs::read(&manifest).unwrap()).unwrap();
    for track in legacy["tracks"].as_array_mut().unwrap() {
        track.as_object_mut().unwrap().remove("midi_options");
    }
    fs::write(&manifest, serde_json::to_vec(&legacy).unwrap()).unwrap();
    let legacy = Session::open(&destination).unwrap();
    assert!(
        legacy
            .project
            .tracks
            .iter()
            .all(|t| t.midi_options == MidiOptions::default())
    );
    let mut corrupt: serde_json::Value =
        serde_json::from_slice(&fs::read(fixture.0.join("project.json")).unwrap()).unwrap();
    corrupt["tracks"][0]["midi_options"]["root"] = 12.into();
    fs::write(&manifest, serde_json::to_vec(&corrupt).unwrap()).unwrap();
    assert!(Session::open(&destination).is_err());
}

#[test]
fn catalog_chords_save_reopen_and_export_with_their_embedded_notes() {
    use daw_core::{Chord, ChordKind};
    let fixture = Fixture::new();
    let mut session = Session::default();
    session.project.tempo_bpm = 123.45;
    let (track, clips) = session
        .project
        .add_midi_chords(
            None,
            1234,
            &[
                Chord {
                    root: 0,
                    kind: ChordKind::MajorSeventh,
                },
                Chord {
                    root: 9,
                    kind: ChordKind::Minor,
                },
            ],
        )
        .unwrap();
    session.project.tracks[0].instrument = Some(daw_core::OscillatorSettings::default().into());
    let folder = fixture.0.join("chords");
    session.save(&folder).unwrap();
    let reopened = Session::open(&folder).unwrap();
    assert!(reopened.warnings.is_empty());
    assert_eq!(reopened.project.tracks[0].id, track);
    assert_eq!(
        reopened.project.tracks[0]
            .clips
            .iter()
            .map(|c| c.id)
            .collect::<Vec<_>>(),
        clips
    );
    for (original, restored) in session.project.assets.iter().zip(&reopened.project.assets) {
        assert_eq!(original.midi_pattern, restored.midi_pattern);
        assert_eq!(original.id, restored.id);
    }
    let settings = daw_media::ExportSettings {
        wav_codec: daw_media::WavCodec::Float32,
        ..Default::default()
    };
    let first = fixture.0.join("original.wav");
    let second = fixture.0.join("reopened.wav");
    session
        .export_with_settings(&first, false, settings)
        .unwrap();
    reopened
        .export_with_settings(&second, false, settings)
        .unwrap();
    assert_eq!(fs::read(&first).unwrap(), fs::read(&second).unwrap());
    let audio = daw_media::decode_wav(&second).unwrap();
    assert!(audio.samples.iter().any(|frame| frame[0].abs() > 0.01));
}

#[test]
fn metadata_inspection_retains_manifest_and_does_not_open_media() {
    let fixture = Fixture::new();
    let source = fixture.wav("inspect.wav", 48_000, 2, 24, false);
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let folder = fixture.0.join("project");
    session.save(&folder).unwrap();
    let path = folder.join("project.json");
    let original = fs::read(&path).unwrap();
    fs::write(&source, b"damaged WAV").unwrap();
    assert!(Session::open(&folder).is_err());
    assert_eq!(
        daw_project::inspect_project(&folder).unwrap(),
        session.project
    );
    fs::remove_file(&source).unwrap();
    assert_eq!(
        daw_project::inspect_project(&folder).unwrap(),
        session.project
    );
    assert_eq!(fs::read(&path).unwrap(), original);
}

#[test]
fn metadata_inspection_validates_manifest_and_normalizes_legacy_revisions_in_memory() {
    let fixture = Fixture::new();
    let path = fixture.0.join("project.json");
    assert!(daw_project::inspect_project(&fixture.0).is_err());
    fs::write(&path, "invalid JSON").unwrap();
    assert!(daw_project::inspect_project(&fixture.0).is_err());
    let mut project = Project {
        sample_rate_hz: 123,
        ..Project::default()
    };
    fs::write(&path, serde_json::to_vec(&project).unwrap()).unwrap();
    assert!(daw_project::inspect_project(&fixture.0).is_err());
    project.sample_rate_hz = 48_000;
    project.stretch_engine = daw_core::StretchEngine::INTEGRATED;
    for revision in [2, 3, 4, 5, 6, 7] {
        project.stretch_engine.revision = revision;
        let original = serde_json::to_vec(&project).unwrap();
        fs::write(&path, &original).unwrap();
        assert_eq!(
            daw_project::inspect_project(&fixture.0)
                .unwrap()
                .stretch_engine,
            daw_core::StretchEngine::INTEGRATED
        );
        assert_eq!(fs::read(&path).unwrap(), original);
    }
}

#[test]
fn beat_sampler_sources_survive_save_as_collection_reopen_and_cancelled_preparation() {
    use daw_core::{BeatEdit, BeatPattern, BeatSubtrack, SamplerInput, SamplerSettings};
    let fixture = Fixture::new();
    let source = fixture.wav("beat-source.wav", 48_000, 2, 24, false);
    let mut session = Session::default();
    let audio_clip = session.import(&source, None, 0).unwrap();
    let imported = session.project.tracks[0]
        .clips
        .iter()
        .find(|c| c.id == audio_clip)
        .unwrap()
        .clone();
    let track = session.project.add_beat_track().unwrap();
    let mut row = BeatSubtrack::new("Sample".into());
    row.instrument.layers[0].sampler = Some(SamplerSettings {
        input: Some(SamplerInput::from(&imported)),
        end_frame: imported.length_frames,
        ..Default::default()
    });
    let id = row.id;
    let sampler = row.instrument.layers[0].sampler.as_ref().unwrap().id;
    session
        .project
        .edit(Edit::Beat {
            track_id: track,
            edit: BeatEdit::Add {
                subtrack: Box::new(row),
                index: 0,
            },
        })
        .unwrap();
    let clip = session.project.add_beat_pattern(track, 0).unwrap();
    session
        .project
        .edit(Edit::ReplaceBeatPattern {
            clip_id: clip,
            pattern: BeatPattern::default().with_step(id, 0, Some(100)).unwrap(),
        })
        .unwrap();
    session.project.tracks.retain(|t| t.id == track);
    session.prepare_stretches().unwrap();
    assert!(session.sampler_audio.contains_key(&sampler));
    let before = session.project.clone();
    assert!(session.prepare_stretches_cancellable(&|| true).is_err());
    assert_eq!(session.project, before);
    let first = fixture.0.join("Beat project");
    session.save(&first).unwrap();
    let report = session
        .source_collection_snapshot(None, 0)
        .unwrap()
        .preflight(None, &|| false)
        .unwrap();
    assert!(report.summary().embedded_references >= 1);
    assert_eq!(report.summary().source_files, 1);
    let outcome = report
        .into_plan()
        .unwrap()
        .execute(&|_| true, &|| false, &mut |_| Ok(()))
        .unwrap();
    outcome.apply(&mut session, None, 0).unwrap();
    fs::remove_file(&source).unwrap();
    let second = fixture.0.join("Copied beat project");
    session.save(&second).unwrap();
    let reopened = Session::open(&second).unwrap();
    assert_eq!(reopened.project.beat(track).unwrap().subtracks[0].id, id);
    assert!(reopened.warnings.is_empty(), "{:?}", reopened.warnings);
    assert!(reopened.sampler_audio.contains_key(&sampler));
    let mut original_audio = vec![[0.0; 2]; 8000];
    let mut reopened_audio = original_audio.clone();
    session.plan().render(0, &mut original_audio);
    reopened.plan().render(0, &mut reopened_audio);
    assert_eq!(original_audio, reopened_audio);
}

#[test]
fn extended_beat_source_preserves_prefix_audio_and_roundtrips_with_its_clip_range() {
    use daw_core::{BeatEdit, BeatPattern, BeatSubtrack, ClipEdge, OscillatorSettings};
    let fixture = Fixture::new();
    let mut session = Session::default();
    let track = session.project.add_beat_track().unwrap();
    let mut row = BeatSubtrack::new("Kick".into());
    row.instrument = OscillatorSettings::default().into();
    let row_id = row.id;
    session
        .project
        .edit(Edit::Beat {
            track_id: track,
            edit: BeatEdit::Add {
                subtrack: Box::new(row),
                index: 0,
            },
        })
        .unwrap();
    let id = session.project.add_beat_pattern(track, 0).unwrap();
    session
        .project
        .edit(Edit::ReplaceBeatPattern {
            clip_id: id,
            pattern: BeatPattern::default()
                .with_step(row_id, 0, Some(100))
                .unwrap(),
        })
        .unwrap();
    let old = session.project.tracks[0].clips[0].clone();
    let mut before = vec![[0.0; 2]; old.length_frames as usize - 480];
    daw_engine::Renderer::new(session.plan()).render_offline(&mut before);
    assert!(before.iter().flatten().any(|s| s.abs() > 0.01));
    let mut extended = old;
    extended.length_frames += 24_000;
    session.project = session
        .project
        .trimmed_clips(&[extended], ClipEdge::Right)
        .unwrap();
    session.prepare_stretches().unwrap();
    let mut after = vec![[0.0; 2]; before.len()];
    daw_engine::Renderer::new(session.plan()).render_offline(&mut after);
    assert_eq!(after, before);
    let folder = fixture.0.join("Extended beat");
    session.save(&folder).unwrap();
    let loaded = Session::open(&folder).unwrap();
    assert_eq!(loaded.project.tracks, session.project.tracks);
    assert_eq!(loaded.project.assets, session.project.assets);
    let mut reopened = vec![[0.0; 2]; after.len()];
    daw_engine::Renderer::new(loaded.plan()).render_offline(&mut reopened);
    assert_eq!(reopened, after);
}

#[cfg(unix)]
#[test]
fn symlink_parent_paths_keep_filesystem_meaning_for_open_import_save_and_export() {
    let fixture = Fixture::new();
    let chosen = fixture.0.join("chosen");
    let physical = fixture.0.join("physical");
    fs::create_dir_all(&chosen).unwrap();
    fs::create_dir_all(physical.join("child")).unwrap();
    std::os::unix::fs::symlink(physical.join("child"), chosen.join("link")).unwrap();
    let source = fixture.wav("sample.wav", 48_000, 2, 16, false);
    fs::copy(&source, physical.join("sample.wav")).unwrap();
    fs::write(chosen.join("sample.wav"), b"different invalid source").unwrap();
    let mut expected = Session::default();
    expected.import(&source, None, 0).unwrap();
    expected.save(&physical).unwrap();
    let mut other = Session::default();
    other.save(&chosen).unwrap();
    let requested = chosen.join("link/..");
    let mut opened = Session::open(&requested).unwrap();
    assert_eq!(opened.project.project_id, expected.project.project_id);
    opened
        .import(&requested.join("sample.wav"), None, 10_000)
        .unwrap();
    opened.export(&requested.join("out.wav"), false).unwrap();
    assert!(physical.join("out.wav").is_file());
    assert!(!chosen.join("out.wav").exists());
    opened.project.master.gain_db = -6.0;
    opened.save(&requested).unwrap();
    assert_eq!(
        Session::open(&physical).unwrap().project.master.gain_db,
        -6.0
    );
    assert_eq!(
        Session::open(&chosen).unwrap().project.project_id,
        other.project.project_id
    );
}

#[test]
fn sends_and_returns_survive_save_open_history_and_float_export() {
    use daw_core::{SendTap, TrackSend};
    use daw_media::{ExportSettings, WavCodec};
    use daw_project::SessionHistory;
    let fixture = Fixture::new();
    let source = fixture.wav("send.wav", 48000, 2, 32, true);
    let mut session = Session::default();
    session.import(&source, None, 0).unwrap();
    let r = session.project.add_return_track().unwrap();
    let t = session.project.tracks[0].id;
    let mut send = TrackSend::new(r);
    send.gain_db = -6.0;
    send.tap = SendTap::PreFader;
    session
        .project
        .edit(Edit::SetTrackSends {
            track_id: t,
            sends: vec![send],
        })
        .unwrap();
    session.project.tracks[0].muted = true;
    let mut reference = vec![[0.0; 2]; session.project.end() as usize];
    session.plan().render(0, &mut reference);
    assert!(reference.iter().any(|s| s[0].abs() > 0.01));
    let folder = fixture.0.join("project");
    session.save(&folder).unwrap();
    let restored = Session::open(&folder).unwrap();
    assert_eq!(restored.project, session.project);
    let output = fixture.0.join("send-output.wav");
    restored
        .export_with_settings(
            &output,
            false,
            ExportSettings {
                wav_codec: WavCodec::Float32,
                ..Default::default()
            },
        )
        .unwrap();
    let decoded = daw_media::decode_wav(&output).unwrap();
    assert_eq!(decoded.samples.len(), reference.len());
    for (a, b) in decoded.samples.iter().zip(&reference) {
        for ch in 0..2 {
            assert!((a[ch] - b[ch]).abs() < 1e-6);
        }
    }
    let mut history = SessionHistory::new(&session, true).unwrap();
    session.project.edit(Edit::DeleteTrack(r)).unwrap();
    history.record(&session).unwrap();
    let undo = history.undo(&session).unwrap();
    assert_eq!(undo.project, restored.project);
}

#[test]
fn opus_sampler_source_prepares_and_reopens_without_reencoding() {
    let fixture = Fixture::new();
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../media/tests/fixtures/tone-2.opus");
    let mut session = Session::default();
    let track = session.project.add_midi_track().unwrap();
    let layer = &mut session.project.tracks[0]
        .instrument
        .as_mut()
        .unwrap()
        .layers[0];
    layer.oscillators.clear();
    layer.sampler = Some(daw_core::SamplerSettings::default());
    let owner = layer.id;
    session = session.with_sampler_file(track, owner, &path).unwrap();
    session.project.validate().unwrap();
    let sampler = session.project.tracks[0]
        .instrument
        .as_ref()
        .unwrap()
        .layers[0]
        .sampler
        .as_ref()
        .unwrap();
    let id = sampler.id;
    assert_eq!(session.audio[&id].samples.len(), 12_000);
    assert_eq!(session.audio[&id].metadata.sample_format, "opus");
    let folder = fixture.0.join("opus-sampler");
    session.save(&folder).unwrap();
    let reopened = Session::open(&folder).unwrap();
    assert!(reopened.warnings.is_empty());
    assert_eq!(*reopened.audio[&id].samples, *session.audio[&id].samples);
}

#[test]
fn saved_time_signature_preserves_audio_midi_timing_render_and_history() {
    use daw_core::{MidiNote, MidiPattern, TimeSignature};
    use daw_project::SessionHistory;
    let fixture = Fixture::new();
    let mut session = Session::default();
    session
        .import(&fixture.wav("meter.wav", 48_000, 2, 24, false), None, 1234)
        .unwrap();
    let track = session.project.add_midi_track().unwrap();
    let clip = session.project.add_midi_pattern(track, 4321).unwrap();
    session
        .project
        .edit(Edit::ReplaceMidiPattern {
            clip_id: clip,
            pattern: MidiPattern {
                length_ticks: 960,
                notes: vec![MidiNote {
                    id: daw_core::Id::new_v4(),
                    start_tick: 123,
                    length_ticks: 456,
                    pitch: 60,
                    velocity: 100,
                }],
            },
        })
        .unwrap();
    session.project.transport.playhead_frame = 2345;
    session.project.transport.r#loop.start_frame = 3456;
    session.project.transport.r#loop.end_frame = 123456;
    let original = session.project.clone();
    let mut before = vec![[0.0; 2]; 8000];
    session.plan().render(0, &mut before);
    let mut history = SessionHistory::new(&session, true).unwrap();
    for signature in [
        TimeSignature {
            numerator: 6,
            denominator: 8,
        },
        TimeSignature {
            numerator: 7,
            denominator: 8,
        },
        TimeSignature {
            numerator: 5,
            denominator: 3,
        },
    ] {
        session
            .project
            .edit(Edit::SetTimeSignature { signature })
            .unwrap();
        history.record(&session).unwrap();
        let mut expected = original.clone();
        expected.time_signature = signature;
        assert_eq!(session.project, expected);
        let mut after = vec![[0.0; 2]; 8000];
        session.plan().render(0, &mut after);
        assert_eq!(before, after);
    }
    let folder = fixture.0.join("saved");
    session.save(&folder).unwrap();
    let reopened = Session::open(&folder).unwrap();
    assert_eq!(
        reopened.project.time_signature,
        session.project.time_signature
    );
    assert_eq!(reopened.project.tracks, original.tracks);
    assert_eq!(reopened.project.transport, original.transport);
    assert_eq!(reopened.project.tempo_bpm, original.tempo_bpm);
    session = history.undo(&session).unwrap();
    assert_eq!(
        session.project.time_signature,
        TimeSignature {
            numerator: 7,
            denominator: 8
        }
    );
    session = history.redo(&session).unwrap();
    assert_eq!(
        session.project.time_signature,
        TimeSignature {
            numerator: 5,
            denominator: 3
        }
    );
}

#[test]
fn normalize_uses_trimmed_dry_sections_individually_and_preserves_saved_sources() {
    use daw_project::{NormalizeOptions, NormalizeProgress};
    use std::sync::atomic::Ordering;
    let f = Fixture::new();
    let path = f.0.join("normalization.wav");
    let mut writer = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 2,
            sample_rate: 48000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )
    .unwrap();
    for i in 0..16000 {
        let value = if i < 4000 {
            0.9
        } else if i < 8000 {
            0.1
        } else if i < 12000 {
            0.01
        } else {
            0.0
        };
        writer.write_sample(value).unwrap();
        writer.write_sample(-value * 0.5).unwrap();
    }
    writer.finalize().unwrap();
    let original_file = fs::read(&path).unwrap();
    let mut session = Session::default();
    let id = session.import(&path, None, 0).unwrap();
    let first = &mut session.project.tracks[0].clips[0];
    assert_eq!(first.id, id);
    first.source_offset_frame = 4000;
    first.length_frames = 4000;
    first.gain_db = -9.0;
    let mut second = first.clone();
    second.id = daw_core::Id::new_v4();
    second.start_frame = 4000;
    second.source_offset_frame = 8000;
    // Loop only the quiet section with a nonzero phase.
    second.repeat = Some(ClipLoop {
        length_frames: 4000,
        phase_frame: 37,
    });
    second.length_frames = 6000;
    let mut silent = second.clone();
    silent.id = daw_core::Id::new_v4();
    silent.start_frame = 10000;
    silent.source_offset_frame = 12000;
    silent.length_frames = 4000;
    silent.repeat = None;
    let ids = [id, second.id, silent.id];
    session.project.tracks[0].clips.extend([second, silent]);
    session.project.tracks[0].gain_db = -40.0;
    session.project.master.gain_db = 6.0;
    let before = session.project.clone();
    let progress = NormalizeProgress::default();
    let edits = session
        .normalize_clips(&ids, NormalizeOptions::default(), &progress)
        .unwrap();
    assert_eq!(session.project, before);
    assert_eq!(progress.done.load(Ordering::Relaxed), 14000);
    assert_eq!(progress.total.load(Ordering::Relaxed), 14000);
    assert_eq!(edits.len(), 2);
    session.project.edit(Edit::Batch(edits)).unwrap();
    assert!((session.project.tracks[0].clips[0].gain_db - 19.0).abs() < 0.001);
    assert!((session.project.tracks[0].clips[1].gain_db - 39.0).abs() < 0.001);
    assert_eq!(
        session.project.tracks[0].clips[2],
        before.tracks[0].clips[2]
    );
    for (clip, previous) in session.project.tracks[0]
        .clips
        .iter()
        .zip(&before.tracks[0].clips)
    {
        let mut expected = previous.clone();
        expected.gain_db = clip.gain_db;
        assert_eq!(*clip, expected);
    }
    let capped = session
        .normalize_clips(
            &ids,
            NormalizeOptions {
                target: 0.0,
                allow_increase: false,
                ..Default::default()
            },
            &NormalizeProgress::default(),
        )
        .unwrap();
    assert!(capped.is_empty());
    let lower = session
        .normalize_clips(
            &ids,
            NormalizeOptions {
                target: -6.0,
                allow_increase: false,
                ..Default::default()
            },
            &NormalizeProgress::default(),
        )
        .unwrap();
    session.project.edit(Edit::Batch(lower)).unwrap();
    assert!((session.project.tracks[0].clips[0].gain_db - 14.0).abs() < 0.001);
    session.save_new(&f.0, "normalized").unwrap();
    let reopened = Session::open(&f.0.join("normalized")).unwrap();
    assert_eq!(reopened.project.tracks, session.project.tracks);
    assert_eq!(fs::read(&path).unwrap(), original_file);
    let cancelled = NormalizeProgress::default();
    cancelled.cancel.store(true, Ordering::Relaxed);
    assert!(
        session
            .normalize_clips(&ids, NormalizeOptions::default(), &cancelled)
            .is_err()
    );
    assert!(
        session
            .normalize_clips(
                &[id, daw_core::Id::new_v4()],
                NormalizeOptions::default(),
                &NormalizeProgress::default()
            )
            .is_err()
    );
    assert!(
        session
            .normalize_clips(
                &ids,
                NormalizeOptions {
                    target: f32::NAN,
                    ..Default::default()
                },
                &NormalizeProgress::default()
            )
            .is_err()
    );
}

#[test]
fn normalize_loudness_and_true_peak_reach_targets_from_prepared_audio_and_fail_atomically() {
    use daw_project::{NormalizeMode, NormalizeOptions, NormalizeProgress};
    let f = Fixture::new();
    let path = f.0.join("loudness.wav");
    let mut writer = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 2,
            sample_rate: 48000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )
    .unwrap();
    for i in 0..48000 {
        let v = (std::f64::consts::TAU * 1000.0 * i as f64 / 48000.0).sin() as f32 * 0.1;
        writer.write_sample(v).unwrap();
        writer.write_sample(-v).unwrap();
    }
    writer.finalize().unwrap();
    let mut session = Session::default();
    let id = session.import(&path, None, 0).unwrap();
    for (mode, target) in [
        (NormalizeMode::Integrated, -23.0),
        (NormalizeMode::TruePeak, -1.0),
    ] {
        let mut normalized = session.clone();
        let edits = normalized
            .normalize_clips(
                &[id],
                NormalizeOptions {
                    mode,
                    target,
                    allow_increase: true,
                },
                &NormalizeProgress::default(),
            )
            .unwrap();
        normalized.project.edit(Edit::Batch(edits)).unwrap();
        let clip = &normalized.project.tracks[0].clips[0];
        let gain = daw_core::linear_gain(clip.gain_db);
        let mut analyzer = audio_analysis::loudness::OfflineAnalyzer::new(48000, mode).unwrap();
        let mut reader = daw_media::FrameReader::new(normalized.audio_for_clip(clip).unwrap());
        for local in 0..clip.length_frames {
            analyzer
                .push(
                    reader
                        .sample(clip.source_frame(local))
                        .unwrap()
                        .map(|v| v * gain),
                )
                .unwrap();
        }
        assert!((analyzer.finish().unwrap().unwrap() - target).abs() < 0.02);
    }
    let mut transformed = session.clone();
    let clip = &mut transformed.project.tracks[0].clips[0];
    clip.stretch = daw_core::ClipStretch::new(1, 2);
    clip.transpose = 12;
    clip.source_offset_frame = 4800;
    clip.length_frames = 9600;
    transformed.prepare_stretches().unwrap();
    let clip = &transformed.project.tracks[0].clips[0];
    let audio = transformed.audio_for_clip(clip).unwrap();
    assert!(audio.frame_count() > session.audio_for_clip(clip).map_or(0, |a| a.frame_count()));
    let mut reader = daw_media::FrameReader::new(audio);
    let expected_peak = (4800..14400)
        .flat_map(|f| reader.sample(f).unwrap())
        .map(f32::abs)
        .fold(0.0f32, f32::max);
    let edits = transformed
        .normalize_clips(
            &[id],
            NormalizeOptions::default(),
            &NormalizeProgress::default(),
        )
        .unwrap();
    transformed.project.edit(Edit::Batch(edits)).unwrap();
    assert!(
        (transformed.project.tracks[0].clips[0].gain_db - (-1.0 - 20.0 * expected_peak.log10()))
            .abs()
            < 0.001
    );
    let asset = session.project.tracks[0].clips[0].asset_id;
    let mut missing = session.clone();
    missing.audio.remove(&asset);
    assert!(
        missing
            .normalize_clips(
                &[id],
                NormalizeOptions::default(),
                &NormalizeProgress::default()
            )
            .is_err()
    );
    let mut too_quiet = session.clone();
    too_quiet.audio.get_mut(&asset).unwrap().samples = std::sync::Arc::new(vec![[1e-5; 2]; 48000]);
    assert!(
        too_quiet
            .normalize_clips(
                &[id],
                NormalizeOptions::default(),
                &NormalizeProgress::default()
            )
            .is_err()
    );
    let mut writer = daw_media::DiskAudioWriter::new(48000).unwrap();
    let samples = session.audio[&asset].samples.clone();
    writer.write(&samples).unwrap();
    let disk = writer
        .finish(48000, session.audio[&asset].metadata.clone())
        .unwrap();
    session.audio.insert(asset, disk);
    let disk_edits = session
        .normalize_clips(
            &[id],
            NormalizeOptions::default(),
            &NormalizeProgress::default(),
        )
        .unwrap();
    assert_eq!(disk_edits.len(), 1);
    let before = session.project.clone();
    let mut invalid = session.project.tracks[0].clips[0].clone();
    invalid.id = daw_core::Id::new_v4();
    invalid.start_frame = 48000;
    invalid.length_frames = 100;
    session.project.tracks[0].clips.push(invalid.clone());
    assert!(
        session
            .normalize_clips(
                &[id, invalid.id],
                NormalizeOptions {
                    mode: NormalizeMode::Integrated,
                    target: -23.0,
                    allow_increase: true
                },
                &NormalizeProgress::default()
            )
            .is_err()
    );
    assert_eq!(
        session.project.tracks[0].clips[0],
        before.tracks[0].clips[0]
    );
}

#[test]
fn timing_maps_markers_and_capture_survive_storage_and_rate_changes() {
    use daw_core::{ArrangementMarker, Id, SignatureEvent, TempoEvent, TimeSignature};
    use daw_project::midi_recording::{CaptureAction, CaptureEvent, MidiCapture};
    let fixture = Fixture::new();
    let mut session = Session::default();
    let track = session.project.add_midi_track().unwrap();
    let mut events = session.project.tempo_events();
    events.push(TempoEvent {
        id: Id::new_v4(),
        start_frame: 48_000,
        bpm: 60.0,
    });
    session
        .project
        .edit(Edit::SetTempoEvents { events })
        .unwrap();
    let mut events = session.project.signature_events();
    events.push(SignatureEvent {
        id: Id::new_v4(),
        start_frame: 72_000,
        signature: TimeSignature {
            numerator: 3,
            denominator: 8,
        },
    });
    session
        .project
        .edit(Edit::SetSignatureEvents { events })
        .unwrap();
    session
        .project
        .edit(Edit::SetMarkers {
            markers: vec![ArrangementMarker {
                id: Id::new_v4(),
                start_frame: 96_000,
                name: "Verse".into(),
                length_frames: Some(96_000),
            }],
        })
        .unwrap();
    let mut capture = MidiCapture::new(session, Id::new_v4(), &[track]);
    capture.start(24_000);
    let token = Id::new_v4();
    capture
        .event(CaptureEvent {
            frame: 24_000,
            action: CaptureAction::Attack {
                token,
                pitch: 60,
                velocity: 100,
            },
        })
        .unwrap();
    capture
        .event(CaptureEvent {
            frame: 96_000,
            action: CaptureAction::Release { token },
        })
        .unwrap();
    let mut session = capture.finish(96_000).unwrap();
    let clip = &session.project.tracks[0].clips[0];
    assert_eq!(clip.length_frames, 72_000);
    let pattern = session
        .project
        .assets
        .iter()
        .find(|a| a.id == clip.asset_id)
        .unwrap()
        .midi_pattern
        .as_ref()
        .unwrap();
    assert_eq!(pattern.notes[0].length_ticks, 1690);
    let expected = session.project.clone();
    let folder = fixture.0.join("maps");
    session.save(&folder).unwrap();
    let loaded = Session::open(&folder).unwrap();
    assert_eq!(loaded.project.timing, expected.timing);
    assert_eq!(loaded.project.markers, expected.markers);
    for rate in daw_core::SAMPLE_RATES {
        let scaled = loaded.project.with_audio_settings(rate, 512).unwrap();
        let clock = scaled.musical_clock().unwrap();
        let frame = (96_000u128 * u128::from(rate) / 48_000) as u64;
        assert!((clock.quarter_at(frame) - (2.0 + 2.0 / 3.0)).abs() < 1e-10);
        assert_eq!(scaled.markers[0].start_frame, frame);
        assert_eq!(scaled.markers[0].length_frames, Some(frame));
    }
}

#[test]
fn source_cleanup_preserves_compound_playback_clipboard_and_undo_owners() {
    use daw_project::{SessionHistory, SourceCleanup};

    let fixture = Fixture::new();
    let keep = fixture.wav("keep.wav", 48_000, 2, 32, true);
    let remove = fixture.wav("remove.wav", 48_000, 2, 32, true);
    let clipboard = fixture.wav("clipboard.wav", 48_000, 2, 32, true);
    let mut session = Session::default();
    let first = session.import(&keep, None, 0).unwrap();
    let track = session.project.tracks[0].id;
    let second = session.import(&remove, Some(track), 4_800).unwrap();
    let third = session.import(&clipboard, Some(track), 9_600).unwrap();
    let keep_asset = session.project.tracks[0].clips[0].asset_id;
    let remove_asset = session.project.tracks[0].clips[1].asset_id;
    let clipboard_asset = session.project.tracks[0].clips[2].asset_id;
    let original_clip = session.project.tracks[0].clips[0].clone();
    let (mut session, _) = session
        .merged_audio_clips(&[first, second], &|| false)
        .unwrap();
    let mut history = SessionHistory::new(&session, false).unwrap();

    // The compound becomes unused, but one member is still used and the
    // third source must remain available for paste.
    session.project.tracks[0].clips = vec![original_clip];
    history.record(&session).unwrap();
    assert!(history.can_undo());
    let mut before = [[0.0; 2]; 512];
    session.plan().render(0, &mut before);

    let result = SourceCleanup::prepare(
        session.clone(),
        history.clone(),
        vec![clipboard_asset],
        || false,
    )
    .unwrap()
    .unwrap();
    assert_eq!(result.removed(), 2);
    drop(result.publish(&mut session, &mut history));
    assert_eq!(
        session
            .project
            .assets
            .iter()
            .map(|a| a.id)
            .collect::<Vec<_>>(),
        [keep_asset, clipboard_asset]
    );
    assert!(!session.audio.contains_key(&remove_asset));
    assert!(session.compound_views.is_empty());
    let mut after = [[0.0; 2]; 512];
    session.plan().render(0, &mut after);
    assert_eq!(before, after);

    let previous = history.undo(&session).unwrap();
    assert!(
        previous
            .project
            .assets
            .iter()
            .any(|a| a.compound_audio.is_some())
    );
    assert!(
        previous.project.tracks[0]
            .clips
            .iter()
            .any(|c| c.id == third)
    );
    assert_eq!(
        history.redo(&previous).unwrap().project.assets,
        session.project.assets
    );
    assert!(keep.exists() && remove.exists() && clipboard.exists());
}

#[test]
fn source_cleanup_export_protects_saved_and_history_sources_until_save() {
    use daw_project::{ExportRegion, SessionHistory, SourceCleanup};

    let fixture = Fixture::new();
    let keep = fixture.wav("keep.wav", 48_000, 2, 32, true);
    let saved_only = fixture.wav("saved.wav", 48_000, 2, 32, true);
    let history_only = fixture.wav("history.wav", 48_000, 2, 32, true);
    let mut session = Session::default();
    session.import(&keep, None, 0).unwrap();
    let track = session.project.tracks[0].id;
    session.import(&saved_only, Some(track), 4_800).unwrap();
    session.project.tracks[0].clips.truncate(1);
    let folder = fixture.0.join("project");
    session.save(&folder).unwrap();
    let mut history = SessionHistory::new(&session, true).unwrap();
    let cleanup = SourceCleanup::prepare(session.clone(), history.clone(), vec![], || false)
        .unwrap()
        .unwrap();
    drop(cleanup.publish(&mut session, &mut history));
    assert!(!history.is_saved());
    session.import(&history_only, Some(track), 4_800).unwrap();
    history.record(&session).unwrap();
    session.project.tracks[0].clips.truncate(1);
    history.record(&session).unwrap();
    let cleanup = SourceCleanup::prepare(session.clone(), history.clone(), vec![], || false)
        .unwrap()
        .unwrap();
    drop(cleanup.publish(&mut session, &mut history));

    let protected = history.export_source_paths(&session).unwrap();
    let region = ExportRegion {
        start_frame: 0,
        end_frame: 4_800,
        include_tail: false,
    };
    for target in [&saved_only, &history_only] {
        let bytes = fs::read(target).unwrap();
        assert!(
            session
                .export_region_with_retained_sources(
                    target,
                    true,
                    Default::default(),
                    region,
                    &protected,
                    |_, _| {},
                )
                .unwrap_err()
                .to_string()
                .contains("source audio file")
        );
        assert_eq!(fs::read(target).unwrap(), bytes);
    }

    let target = fixture.0.join("late-alias.wav");
    let mut linked = false;
    let late = session.export_region_with_retained_sources(
        &target,
        true,
        Default::default(),
        region,
        &protected,
        |_, _| {
            if !linked {
                fs::hard_link(&saved_only, &target).unwrap();
                linked = true;
            }
        },
    );
    assert!(linked);
    assert!(late.unwrap_err().to_string().contains("source audio file"));
    assert_eq!(fs::read(&target).unwrap(), fs::read(&saved_only).unwrap());
    assert_eq!(Session::open(&folder).unwrap().project.assets.len(), 2);

    let saved = session
        .save_snapshot(Some(&history))
        .unwrap()
        .save(&folder)
        .unwrap();
    saved.apply(&mut session, Some(&mut history)).unwrap();
    assert!(history.is_saved());
    assert_eq!(Session::open(&folder).unwrap().project.assets.len(), 1);
    let protected = history.export_source_paths(&session).unwrap();
    assert!(!protected.contains(&saved_only));
    assert!(protected.contains(&history_only));
}
