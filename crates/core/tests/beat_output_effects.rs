use InstrumentComponent::{Effect, Macros};
use daw_core::*;

#[test]
fn beat_track_effect_moves_and_copies_keep_local_macro_routes() {
    for duplicate in [false, true] {
        let mut project = Project::default();
        let parent = project.add_beat_track().unwrap();
        let other = project.add_beat_track().unwrap();
        let bus = &mut project.tracks[0].beat.as_mut().unwrap().output;
        bus.macro_module.add();
        let provider = ModulationSourceId {
            layer: bus.id,
            unit: bus.macro_module.controls[0].id,
        };
        let mut effect = EffectInstance::drive_v2();
        let id = effect.id;
        let EffectSettings::DriveV2(settings) = &mut effect.unit else {
            unreachable!()
        };
        let mut route = Modulation::new(ModulationParameter::DriveGain);
        route.source = Some(provider);
        route.amount = 0.25;
        let route_id = route.id;
        settings.modulations.push(route);
        project.tracks[0].effects = vec![effect, EffectInstance::filter()];
        project.validate().unwrap();
        let target = EffectChainTarget::Track(parent);
        assert!(!project.can_transfer_effects(target, EffectChainTarget::Track(other), &[id]));
        let transfer = project
            .transfer_effects(target, target, &[id], 2, duplicate)
            .unwrap();
        let selected = transfer.selected[0];
        project.edit(transfer.edit).unwrap();
        let effects = project.effect_chain(target).unwrap().0;
        assert_eq!(effects.len(), if duplicate { 3 } else { 2 });
        assert_eq!(effects.last().unwrap().id, selected);
        let route = &effects.last().unwrap().unit.modulations()[0];
        assert_eq!(route.source, Some(provider));
        assert_eq!(route.amount, 0.25);
        assert_eq!(selected == id, !duplicate);
        assert_eq!(route.id == route_id, !duplicate);
        let reopened: Project =
            serde_json::from_value(serde_json::to_value(&project).unwrap()).unwrap();
        reopened.validate().unwrap();
        assert_eq!(reopened, project);
    }
}

#[test]
fn legacy_final_output_load_preserves_effect_order_and_hidden_controls() {
    for explicit in [false, true] {
        for hidden in [false, true] {
            for parent_target in [false, true] {
                let mut project = Project::default();
                let parent = project.add_beat_track().unwrap();
                let output = project.beat(parent).unwrap().output.id;
                let target = EffectChainTarget::Layer {
                    track: if parent_target { parent } else { output },
                    layer: output,
                };
                // Catalog additions intentionally leave the optional layout empty.
                for effect in [
                    EffectInstance::drive_v2(),
                    EffectInstance::chorus(),
                    EffectInstance::filter(),
                ] {
                    let mut effects = project.effect_chain(target).unwrap().0.to_vec();
                    effects.push(effect);
                    project.edit(target.edit(effects, false)).unwrap();
                }
                let ids: Vec<_> = project
                    .effect_chain(target)
                    .unwrap()
                    .0
                    .iter()
                    .map(|e| e.id)
                    .collect();
                let [a, b, c] = [ids[0], ids[1], ids[2]];
                let bus = &mut project.tracks[0].beat.as_mut().unwrap().output;
                bus.macro_module.add();
                bus.macro_module.present = !hidden;
                if explicit {
                    bus.component_order = vec![Effect(a), Macros, Effect(b), Effect(c)];
                }
                project.validate().unwrap();
                let transfer = project
                    .transfer_effects(target, target, &[c], 1, false)
                    .unwrap();
                let transfer = project
                    .position_inline_effects(transfer, target, Some(Effect(b)))
                    .unwrap();
                project.edit(transfer.edit).unwrap();
                assert_eq!(
                    project
                        .effect_chain(target)
                        .unwrap()
                        .0
                        .iter()
                        .map(|e| e.id)
                        .collect::<Vec<_>>(),
                    vec![a, c, b]
                );
                assert!(
                    project
                        .beat(parent)
                        .unwrap()
                        .output
                        .component_order
                        .contains(&Macros)
                );
                let transfer = project
                    .transfer_effects(target, target, &[a], 3, false)
                    .unwrap();
                let transfer = project
                    .position_inline_effects(transfer, target, None)
                    .unwrap();
                project.edit(transfer.edit).unwrap();
                assert_eq!(
                    project
                        .effect_chain(target)
                        .unwrap()
                        .0
                        .iter()
                        .map(|e| e.id)
                        .collect::<Vec<_>>(),
                    vec![c, b, a]
                );
                // A library copy gets a fresh identity and uses the same inline path.
                let library = EffectInstance::drive_v2();
                let library_id = library.id;
                project.master.effects.push(library.clone());
                let transfer = project
                    .transfer_effects(EffectChainTarget::Master, target, &[library_id], 0, true)
                    .unwrap();
                let copied = transfer.selected[0];
                let transfer = project
                    .position_inline_effects(transfer, target, Some(Effect(c)))
                    .unwrap();
                project.edit(transfer.edit).unwrap();
                let effects = project.effect_chain(target).unwrap().0;
                assert_eq!(
                    effects.iter().map(|e| e.id).collect::<Vec<_>>(),
                    vec![copied, c, b, a]
                );
                assert_ne!(copied, library_id);
                assert_eq!(effects[0].unit, library.unit);
                let saved = serde_json::to_value(&project).unwrap();
                let reopened: Project = serde_json::from_value(saved).unwrap();
                reopened.validate().unwrap();
                assert_eq!(
                    reopened
                        .effect_chain(EffectChainTarget::Track(parent))
                        .unwrap()
                        .0,
                    effects
                );
                let bus = &reopened.beat(parent).unwrap().output;
                assert!(bus.effects.is_empty());
                assert_eq!(bus.component_order, [Macros]);
                assert_eq!(bus.macro_module.present, !hidden);
            }
        }
    }
}
