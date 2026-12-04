# Manage installed plugins

## Scan for plugins

Use `daw-cli plugin.catalog.scan` to discover VST3 and CLAP plugin descriptors.
Use the saved catalog to find identities for the separate installation
commands or use the [desktop plugin browser](../plugins.md).

```sh
daw-cli plugin.catalog.scan
daw-cli --json plugin.catalog.list
daw-cli plugin.catalog.scan --mode retry-failed
daw-cli plugin.catalog.scan --mode rescan
daw-cli plugin.catalog.scan --mode rebuild
```

### Search locations and cache

The command searches the platform's user and system plugin folders, plus
CLAP_PATH. Default installations need no path configuration. It keeps a local
catalog, lists failed modules as unavailable and keeps shadowed duplicate entries.
An unchanged failed module is skipped until you use `--mode retry-failed`. Changing
the installed module triggers a new scan. Each scan has a ten-second timeout.

Use `--mode rescan` to inspect unchanged modules again, including failed modules.
`--mode rebuild` rebuilds the local catalog; it does not change project data or
uninstall plugins.

The CLI launches itself in isolated scanner mode; no helper install is required.
Use `--scanner PATH` to select an optional standalone helper. Use `--cache FILE` for a
separate catalog. See the [development build instructions](../development/README.md#plugin-catalog-scanner).

## List discovered plugins

`plugin.catalog.list` reads the saved catalog without loading plugin code or checking its
current installation. Its availability labels describe the last scan. JSON
includes the saved module paths, identities, scan status and metadata.

Legacy `plugins` retains its original flags and raw registry JSON output.

## Scan failures

Failed plugin scans produce unavailable entries and do not stop other scans.
Use `--mode retry-failed` to check failed modules again. Cache/output/scanner
setup errors return exit code 1. Invalid arguments return 2.

## Add and inspect saved hosted units

Save and close the project in the desktop app. Scan without `--cache` to
refresh the default registry used by installation. Read the available
plugin's `key` from the default catalog.

```sh
daw-cli --json plugin.catalog.list
daw-cli --project MyProject plugin.instance.add --owner master --plugin-id PLUGIN_KEY
daw-cli --project MyProject plugin.instance.list --owner master
```

Replace `PLUGIN_KEY` with the exact listed key. The example adds an
effect to Master. Use `source:OWNER_UUID:LAYER_UUID` for a plugin
instrument on an empty regular layer. Use
[`instrument.layer.list`](catalog.md#saved-owners-and-controls) to find
the layer ID and the [listed owner forms](catalog.md#saved-owners-and-controls)
for other effects. The list command reads saved instances without
activating them.

## Render a project with plugins

```sh
daw-cli --project MyProject project.export.mix --output mix.wav
daw-cli --project MyProject project.export.mix --output draft.wav --allow-missing-plugins
```

Rendering uses independent plugin instances, saved opaque state and the shared
engine. It needs no display or audio device. The default is strict: missing or
quarantined plugins fail the export. The explicit degraded option warns for each
missing unit, substitutes a latency-aligned dry effect or silent instrument, and
keeps the saved project unchanged. Available-plugin processing or state failures
still fail. Failed exports do not replace the destination.
