# Documentation and dependency licenses

## Independent time-stretch implementation

- Timestretch has a mandatory independent implementation rule: under no circumstances take code directly from Rubber Band. Do not copy, translate, port, adapt, or mechanically rewrite its implementation code, tests, comments, tables, or implementation-specific pseudocode, including through AI tools or intermediary projects. Do not inspect its implementation source to guide the new engine. Use public papers, mathematical descriptions, and documented behavior, and record provenance and prior exposure honestly. Independently written adapters may call the separately licensed Rubber Band library through its public API for comparison and the existing backend; keep it outside the BSD engine's dependency graph. No licensing offer, deadline, or acceptance result waives this rule. Follow [the full rule](../../../specs/audio/timestretch.md#mandatory-independent-implementation-rule) and [independent implementation gate](../../../specs/acceptance/timestretch.md#independent-implementation-gate).

## Documentation placement and organization

### Choose the destination and audience

- Keep README focused on the project: its purpose, current features, limitations, planned work, and documentation/license links. Keep Windows, macOS, and Linux prerequisites, build steps, packaging, plugin builds, CI downloads, and build troubleshooting in `docs/development/`, with a short link from README. Put contribution rules, architecture guidance, and validation workflows in `AGENTS.md` and its linked instruction files. Put user instructions in `docs/` and implementation requirements and acceptance criteria in `specs/`; update the appropriate files when behavior or architecture changes.
- Keep README's **Current features** section at a high level. Summarize user-facing capabilities and list all available instrument components and effects. Link to detailed documentation instead of describing individual controls, gestures, shortcuts, parameter ranges, UI dimensions/colors, or implementation rules.
- Keep README's **Status and planned work** section at a high level. Summarize the current state, important limitations, and planned capabilities. Put task-oriented interaction guidance in `docs/`. Put exact UI layout rules and internal architecture in `specs/`.
- Treat `docs/` outside `docs/development/` as user-facing documentation only. Keep practical build, setup, packaging, and CI guides for developers in `docs/development/`; contributor rules stay in `AGENTS.md` and its linked instruction files and implementation contracts stay in `specs/`. Explain how to complete tasks, use controls, interpret results, and handle practical limits or failures. Include defaults, units, and ranges when they help a user operate the application. Describe current behavior in the present tense and clearly label planned features.
- Put implementation material exclusively in `specs/`: crate/module ownership, APIs and symbols, algorithms, schemas and migrations, stable IDs, callback/threading rules, exact widget geometry or paint rules, dependency research, implementation plans, acceptance matrices, commands/results from development checks, and validation history. Keep contributor instructions in `AGENTS.md` and its linked instruction files. A parameter range or audible limitation belongs in a user guide; the code and test contract that enforces it belongs in a specification.
- For user-visible changes, update the relevant user guide and implementation specification separately. Write each for its audience; do not copy implementation paragraphs into `docs/` or append dated engineering change logs there. For internal-only changes, update only the relevant specification and validation record. User guides do not need changes merely because an internal API changed.

### Organize topics and subsections

- Organize both trees by topic. Put effect-unit guides/specifications in `docs/effects/` and `specs/effects/`, view guides/contracts in `docs/views/` and `specs/views/`, and instrument components in each tree’s `instruments/` folder. Use `modulation/`, `editing/`, and `audio/` for those topics. Put project/save/export guides in `docs/projects/`; keep global architecture in `specs/architecture/`, acceptance plans in `specs/acceptance/`, and executed-check history in `specs/validation/`. Keep topic documents out of the tree roots; reserve roots for indexes and high-level overviews. Reuse existing topic folders before creating another category.
- When a document covers several topics, give each topic a section with a descriptive heading. Keep related instructions, explanations, and limits together. In user guides, order sections by the reader's workflow where it applies.
- Split a section into subsections when it covers distinct tasks, controls, or
  groups of limits that readers may need to find separately. Use descriptive
  headings one level below the parent heading. Keep a short, focused section
  or a single continuous procedure together. When adding subsections to an
  existing document, preserve its meaning, procedure order, and linked headings.

### Check links, commands and evidence

- When moving technical material out of a user guide, preserve requirements, decisions, provenance, and historical validation evidence in `specs/`. Update incoming links and anchors. Keep user-guide navigation in `docs/README.md` and technical navigation in `specs/README.md`. Check documentation links and review `docs/` for implementation leakage before completion.
- For behavior changes, record completed checks in `specs/validation/README.md`: behavior covered, commands/results, and remaining native/device/platform checks. Retain historical evidence and identify superseded behavior clearly. Do not claim a check that was not run.
- Document defaults, units, bounds, cancellation, and failure behavior. Keep confirmed requirements separate from proposals. Use numbered steps for procedures and tables for comparisons. Use repository-relative links and verify that targets exist.
- When a change affects a user-visible workflow, public command, supported platform or format, or delivery artifact, check its owning guide and specification, summary and index links, and acceptance evidence. Compare changing values with the source definitions. Identify the tested platform or revision when linking results.
- Keep versions tied to Cargo manifests/lockfile and the toolchain file; avoid copying changing test counts or versions into the repository instructions. Update the applicable instruction files when structure or workflow changes.

## Pull request descriptions

Use the same Plain Language rules as the docs and specifications. Write short,
direct sentences in active voice. Use one term for each concept. Avoid jargon
and define unfamiliar terms when you need them. Describe only the work in the
pull request and the results you verified.

1. Start with a short paragraph that explains why the change is needed. For an
   improvement, state the issue. For a new feature, state the requirement and
   why it was needed. For a bug fix, state the issue and its root cause. Briefly
   summarize what changed and identify any breaking changes.
2. Follow with a short technical paragraph. Explain how you implemented the
   change and name the affected areas. Include the details reviewers need to
   understand the change.
3. Add an optional **Results** section after the two paragraphs. Use a bullet
   for each measured outcome or completed check. Include relevant limits.

Use the [GitHub pull request template](../../../.github/pull_request_template.md)
for this structure.

## Changelog checks

Use the changelog rule in [AGENTS.md](../../../AGENTS.md) to decide what
belongs in [CHANGELOG.md](../../../CHANGELOG.md). Apply the rule to each change
in a mixed diff. Describe the user-facing outcome of a change. Flag test
coverage and results in release notes, including when they appear in an
entry that also describes a user-facing change. Record them in the validation
record. Flag new entries that cover only exempt changes.

Check whether the previous release included the feature. For a feature that
first ships in the upcoming release, check that **Added** announces the
feature. Flag any mention of fixes or changes to that feature within the
same release, including details folded into the **Added** entry.

In a comparison, inventory the changes from the pinned base and head before
reading the changelog for coverage. Map each change that requires an entry to
an accurate **Unreleased** entry under the applicable category. One entry can
cover related changes. Check the head even when `CHANGELOG.md` is absent from
the diff. Check new claims about the comparison against the implementation.
Check corrections to earlier entries against their release evidence. When a
release locks notes, verify that existing entries move intact into the release
section. Flag unexplained removals or changes to prior entries.

For a PR, check that its description accounts for material changes that
require changelog entries. A short summary can group related changes without
repeating the release notes. Record missing changelog coverage and missing
PR description coverage with the evidence for each.

In a standalone snapshot review, check changelog structure and verify claims
where evidence exists. A missing entry for a newly introduced change requires
comparison evidence.

## Dependency notices

- The SoundDesk workspace defaults to GPL-3.0-or-later. Keep the explicit BSD-2-Clause grants in the standalone `audio-analysis`, `dsp-support/analysis-kernels`, `timestretch` and `timestretch-cli` manifests and their package license files. See the root `NOTICE` for scope and retain original copyright and third-party notices. Include the license and matching corresponding source with distributed SoundDesk and plugin binaries.
- When adding or changing a bundled dependency, retain its license and source notices and update packaging. Do not remove notices because a library is linked statically.
- Media notices belong in `crates/media/assets/licenses`. Preserve Rubber Band's GPL v2 text in `RubberBand-GPL.txt`, its source notice, and the Speex and KissFFT notices, including `RubberBand-Speex.txt`. Preserve LAME notices as well.
- EQ dependency notices belong in `crates/equalizer/assets/licenses`; packaging includes them with the oscillator notices.
- Oscillator dependency notices belong in `crates/oscillator/assets/licenses`; macOS packaging includes them. Keep the same notices with other distributions.
- Font assets/notices belong in `crates/unit-ui/assets`; icon assets/notices stay in `crates/ui/assets`. Other shared font notices belong in `crates/unit-ui/assets/licenses`, SoundDesk UI dependency notices in `crates/ui/assets/licenses`, and plugin window notices in `crates/plugin-window/assets/licenses`. `tools/package_macos.sh` copies these notices into the bundle; keep equivalent notices with other distributions.
