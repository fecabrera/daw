"""Check CLI exit codes and deterministic export using the generated demo."""
import copy
import json
import os
import shutil
from pathlib import Path
import subprocess
import tempfile
import uuid
import wave

ROOT = Path(__file__).resolve().parents[1]
TARGET = ROOT / os.environ.get("CARGO_TARGET_DIR", "target")
BINARY = TARGET / "debug" / ("daw-cli.exe" if os.name == "nt" else "daw-cli")


def run(expected, *args, cwd=None):
    env = dict(os.environ, DISPLAY="", WAYLAND_DISPLAY="")
    result = subprocess.run([str(BINARY), *map(str, args)], capture_output=True, text=True, encoding="utf-8", env=env, cwd=cwd)
    print(f"CLI {args[0]} {result.returncode} (expected {expected})", flush=True)
    assert result.returncode == expected, (args, result.returncode, result.stderr)
    return result


def check_collect_sources(parent, manifest):
    # Use private copies: collection must never change tracked demo sources.
    root = parent / "collection"
    originals = root / "originals"
    folder = root / "Saved project"
    originals.mkdir(parents=True)
    folder.mkdir()
    collected = copy.deepcopy(manifest)
    for index, asset in enumerate(collected["assets"]):
        source = Path(asset["source"]["path"])
        target = originals / f"{index}-café{source.suffix}"
        shutil.copyfile(source, target)
        asset["source"]["path"] = str(target)
    project = folder / "project.json"
    project.write_text(json.dumps(collected), encoding="utf-8")
    before = project.read_bytes()
    source_bytes = {p.name: p.read_bytes() for p in originals.iterdir()}
    reference = root / "before.wav"
    run(0, "render", "--project", folder, "--output", reference)
    assert "Files to copy:" in run(0, "collect-sources", "--dry-run", cwd=folder).stdout
    assert project.read_bytes() == before
    assert sorted(p.name for p in folder.iterdir()) == ["project.json"]
    run(0, "collect-sources", "--project", folder)
    assert {p.name: p.read_bytes() for p in originals.iterdir()} == source_bytes
    originals.rename(root / "originals-offline")
    moved = root / "移動 project"
    folder.rename(moved)
    run(0, "validate", "--project", moved)
    rendered = root / "after.wav"
    run(0, "render", "--project", moved, "--output", rendered)
    assert reference.read_bytes() == rendered.read_bytes()
    assert "Collected files: 0" in run(0, "collect-sources", cwd=moved).stdout
    assert "--dry-run" in run(0, "collect-sources", "--help").stdout
    run(2, "collect-sources", "--unknown")
    absent = root / "absent"
    run(1, "collect-sources", "--project", absent)
    assert not absent.exists()
    blocked = root / "blocked"
    blocked.mkdir()
    blocked_manifest = blocked / "project.json"
    blocked_manifest.write_bytes(before)
    for options in [(), ("--dry-run",)]:
        result = run(1, "collect-sources", "--project", blocked, *options)
        assert "Collection blocked" in result.stderr
        assert blocked_manifest.read_bytes() == before
        assert sorted(p.name for p in blocked.iterdir()) == ["project.json"]


def check_compound_audio(parent, manifest):
    folder = parent / "compound"
    folder.mkdir()
    project = folder / "project.json"
    baseline = copy.deepcopy(manifest)
    baseline["tracks"] = [baseline["tracks"][0]]
    track = baseline["tracks"][0]
    track.update(gain_db=0.0, pan=0.0, effects=[], muted=False, soloed=False)
    first = copy.deepcopy(track["clips"][0])
    first.update(start_frame=0, length_frames=4800, source_offset_frame=0, gain_db=-3.0)
    second = copy.deepcopy(first)
    second.update(id=str(uuid.uuid4()), start_frame=10400, length_frames=3200,
                  source_offset_frame=8000, gain_db=-6.0)
    track["clips"] = [first, second]
    project.write_text(json.dumps(baseline))
    reference = folder / "before.wav"
    run(0, "render", "--project", folder, "--output", reference)
    merged = copy.deepcopy(baseline)
    source_id = str(uuid.uuid4())
    members = copy.deepcopy(track["clips"])
    for member in members:
        member["id"] = str(uuid.uuid4())
    merged["assets"].append(dict(
        id=source_id, name="Merged audio",
        source=dict(kind="compound_audio", storage="embedded", path_kind="embedded", path=""),
        source_metadata=dict(sample_rate_hz=merged["sample_rate_hz"], channels=2,
                             sample_format="ieee_float", bits_per_sample=32),
        decoded_frame_count=13600, compound_audio=dict(version=1, members=members)))
    wrapper = copy.deepcopy(first)
    inherited = dict(length_frames=0, midpoint=0.5, midpoint_position=0.5,
                     crossfade=False, inherit_source=True)
    wrapper.update(asset_id=source_id, length_frames=13600, gain_db=0.0,
                   fades=dict(fade_in=inherited, fade_out=inherited))
    merged["tracks"][0]["clips"] = [wrapper]
    project.write_text(json.dumps(merged))
    run(0, "validate", "--project", folder)
    run(0, "tracks", track["name"], "--project", folder)
    output = folder / "after.wav"
    run(0, "render", "--project", folder, "--output", output)
    assert reference.read_bytes() == output.read_bytes()
    run(0, "collect-sources", "--project", folder)
    assert json.loads(project.read_text())["assets"][-1]["source"]["kind"] == "compound_audio"
    unsupported = copy.deepcopy(merged)
    unsupported["assets"][-1]["compound_audio"]["version"] = 99
    project.write_text(json.dumps(unsupported))
    run(1, "validate", "--project", folder)


def main():
    assert BINARY.exists(), "Build daw-cli first"
    manifest = json.loads((ROOT / "examples/demo/project.json").read_text())
    for asset in manifest["assets"]:
        asset["source"]["path"] = str((ROOT / "examples/demo" / asset["source"]["path"]).resolve())
        asset["source"]["path_kind"] = "absolute"
    with tempfile.TemporaryDirectory(prefix="daw-cli-check-") as temp:
        folder = Path(temp)
        check_collect_sources(folder, manifest)
        check_compound_audio(folder, manifest)
        project = folder / "project.json"
        project.write_text(json.dumps(manifest))
        run(0, "validate", "--project", folder)
        original = project.read_bytes()
        listed = run(0, "tracks", cwd=folder).stdout
        assert listed == run(0, "tracks", "--project", folder).stdout
        for track in manifest["tracks"]:
            assert track["id"] in listed
        name = manifest["tracks"][0]["name"]
        details = run(0, "tracks", name, "--project", folder).stdout
        assert manifest["tracks"][0]["id"] in details
        assert "End (exclusive):" in details
        assert "Track not found" in run(1, "tracks", "not a saved track", cwd=folder).stderr
        run(2, "tracks", "extra", "argument", cwd=folder)
        run(1, "tracks", "--project", folder / "absent")
        assert project.read_bytes() == original
        duplicate = copy.deepcopy(manifest)
        for track in duplicate["tracks"]:
            track["name"] = "Bäss synth"
        project.write_text(json.dumps(duplicate))
        details = run(0, "tracks", "Bäss synth", cwd=folder).stdout
        assert details.count('Track: "Bäss synth"') == len(duplicate["tracks"])
        run(1, "tracks", "bäss synth", cwd=folder)
        project.write_bytes(original)
        first, second = folder / "a.wav", folder / "b.wav"
        run(0, "render", "--project", folder, "--output", first)
        run(0, "render", "--project", folder, "--output", second)
        assert first.read_bytes() == second.read_bytes()
        with wave.open(str(first)) as output:
            assert (output.getnchannels(), output.getsampwidth(), output.getframerate(), output.getnframes()) == (2, 3, 48000, 576000)
        run(1, "render", "--project", folder, "--output", first)
        run(0, "render", "--project", folder, "--output", first, "--overwrite")
        pcm16 = folder / "pcm16.wav"
        run(0, "render", "--project", folder, "--output", pcm16, "--codec", "pcm16")
        with wave.open(str(pcm16)) as output:
            assert (output.getnchannels(), output.getsampwidth(), output.getframerate(), output.getnframes()) == (2, 2, 48000, 576000)
        float32 = folder / "float32.wav"
        run(0, "render", "--project", folder, "--output", float32, "--codec", "float32")
        assert float32.read_bytes()[:4] == b"RIFF"
        for bitrate, index in [(128, 9), (192, 11), (256, 13), (320, 14)]:
            mp3 = folder / f"{bitrate}.mp3"
            run(0, "render", "--project", folder, "--output", mp3, "--bitrate", bitrate)
            data = mp3.read_bytes()
            assert data[0] == 0xff and data[1] & 0xfe == 0xfa
            assert data[2] >> 4 == index and data[2] & 0x0c == 4
            run(1, "render", "--project", folder, "--output", mp3)
            run(0, "render", "--project", folder, "--output", mp3, "--format", "mp3", "--bitrate", bitrate, "--overwrite")
            assert mp3.read_bytes() == data
        for options in [("--format", "mp3"), ("--bitrate", "320"), ("--codec", "invalid")]:
            run(2, "render", "--project", folder, "--output", first, *options)
        run(2, "render", "--project", folder, "--output", folder / "invalid.mp3", "--bitrate", "7")
        run(2, "render", "--project", folder, "--output", folder / "invalid.mp3", "--codec", "pcm16")
        # Keep codec smoke coverage short; quality/rate coverage lives in media tests.
        aac_project = copy.deepcopy(manifest)
        aac_project["tracks"] = aac_project["tracks"][:1]
        aac_project["tracks"][0]["clips"] = aac_project["tracks"][0]["clips"][:1]
        aac_project["tracks"][0]["clips"][0].update(start_frame=0, length_frames=4800)
        project.write_text(json.dumps(aac_project))
        for bitrate in (128, 192, 256, 320):
            aac = folder / f"{bitrate}.aac"
            run(0, "render", "--project", folder, "--output", aac, "--bitrate", bitrate)
            data = aac.read_bytes()
            offset, packets = 0, 0
            while offset < len(data):
                assert len(data) - offset >= 7
                header = data[offset:offset + 7]
                assert header[0] == 0xff and header[1] & 0xf6 == 0xf0
                assert header[2] >> 6 == 1  # AAC-LC
                assert header[2] >> 2 & 15 == 3  # 48 kHz
                assert ((header[2] & 1) << 2) | (header[3] >> 6) == 2
                length = ((header[3] & 3) << 11) | (header[4] << 3) | (header[5] >> 5)
                assert length >= 7 and offset + length <= len(data)
                offset += length
                packets += 1
            assert packets == 6  # ceil(4800 / 1024) plus codec overlap flush
            run(1, "render", "--project", folder, "--output", aac)
            run(0, "render", "--project", folder, "--output", aac, "--format", "aac", "--bitrate", bitrate, "--overwrite")
            assert aac.read_bytes() == data
        for options in [("--codec", "pcm16"), ("--bitrate", "7"), ("--format", "wav")]:
            run(2, "render", "--project", folder, "--output", folder / "invalid.aac", *options)
        run(2, "render", "--project", folder, "--output", folder / "invalid.m4a", "--format", "aac")
        # Opus imports use the same decoder without graphics or a device.
        for name, frames, channels in [("tone-2.opus", 12000, 2), ("recorder.opus", 102408, 1)]:
            opus_project = copy.deepcopy(aac_project)
            opus_project["assets"] = opus_project["assets"][:1]
            opus_source = ROOT / f"crates/media/tests/fixtures/{name}"
            opus_bytes = opus_source.read_bytes()
            opus_project["assets"][0].update(
                name=name, decoded_frame_count=frames,
                source={"kind": "external", "path": str(opus_source), "path_kind": "absolute"},
                source_metadata={"sample_rate_hz": 48000, "channels": channels,
                                 "sample_format": "opus", "bits_per_sample": 0})
            opus_project["tracks"][0]["clips"][0].update(source_offset_frame=0, length_frames=frames)
            project.write_text(json.dumps(opus_project))
            run(0, "validate", "--project", folder)
            opus_mix = folder / f"opus-import-{name}.wav"
            run(0, "render", "--project", folder, "--output", opus_mix, "--codec", "pcm16")
            with wave.open(str(opus_mix)) as output:
                assert output.getnframes() == frames and output.getframerate() == 48000
                assert any(output.readframes(frames))
            assert opus_source.read_bytes() == opus_bytes
        for extension in ("opus", "ogg"):
            destination = folder / f"unsupported.{extension}"
            run(2, "render", "--project", folder, "--output", destination)
            assert not destination.exists()
        project.write_text(json.dumps(manifest))
        # A unity group is a real processing bus and preserves the flat mix.
        grouped = copy.deepcopy(manifest)
        group = copy.deepcopy(grouped["tracks"][0])
        group.update(id=str(uuid.uuid4()), name="Group bus", kind="group",
                     clips=[], effects=[], gain_db=0.0, pan=0.0,
                     muted=False, soloed=False, group_collapsed=True)
        group.pop("instrument", None)
        for track in grouped["tracks"]:
            track["group_id"] = group["id"]
        grouped["tracks"].insert(0, group)
        project.write_text(json.dumps(grouped))
        run(0, "validate", "--project", folder)
        listed = run(0, "tracks", cwd=folder).stdout
        for track in grouped["tracks"]:
            assert track["id"] in listed
        assert f'Direct children: {len(manifest["tracks"])}' in run(0, "tracks", "Group bus", cwd=folder).stdout
        group_mix = folder / "group-mix.wav"
        run(0, "render", "--project", folder, "--output", group_mix)
        assert group_mix.read_bytes() == first.read_bytes()
        missing = copy.deepcopy(manifest)
        missing["assets"][0]["source"]["path"] = str(folder / "missing.wav")
        project.write_text(json.dumps(missing))
        assert not run(0, "tracks", cwd=folder).stderr
        assert "Missing source" in run(0, "validate", "--project", folder).stderr
        assert "Missing source" in run(0, "render", "--project", folder, "--output", folder / "missing-mix.wav").stderr
        expanded = copy.deepcopy(manifest)
        for _ in range(4):
            track = copy.deepcopy(manifest["tracks"][0])
            track["id"] = str(uuid.uuid4())
            for clip in track["clips"]:
                clip["id"] = str(uuid.uuid4())
            expanded["tracks"].append(track)
        assert len(expanded["tracks"]) == 8
        project.write_text(json.dumps(expanded))
        run(0, "validate", "--project", folder)
        run(0, "render", "--project", folder, "--output", folder / "eight-tracks.wav")
        empty = copy.deepcopy(manifest)
        empty["tracks"] = []
        project.write_text(json.dumps(empty))
        assert "No tracks." in run(0, "tracks", cwd=folder).stdout
        project.write_text("invalid json")
        run(1, "tracks", cwd=folder)
        run(1, "validate", "--project", folder)
        run(2, "render")
    print("CLI smoke check passed: compound audio, source collection, track inspection, Opus imports, WAV/MP3/AAC codecs and bitrates, repeatability, missing sources, eight-track projects, group buses, overwrite, and exit codes")


if __name__ == "__main__":
    main()
