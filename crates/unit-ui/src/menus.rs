//! Shared dropdown/context-menu presentation and catalog list spacing.
use egui::{ComboBox, InnerResponse, Style, TextStyle, Ui, Vec2, WidgetText};

pub const ITEM_PADDING: i8 = 4;
pub const ITEM_CORNER_RADIUS: egui::CornerRadius = egui::CornerRadius::same(5);
pub const OUTER_MARGIN: i8 = 4;
pub const ITEM_SPACING: f32 = 4.0;
pub const MIN_WIDTH: f32 = 140.0;

/// Keep a visible gap between action labels and right-aligned shortcuts.
pub fn action_button(label: impl Into<WidgetText>) -> egui::Button<'static> {
    egui::Button::new(label.into()).gap(ITEM_SPACING)
}

/// A toggle with the same hit area, padding and highlight as a menu action.
pub fn checkbox(ui: &mut Ui, checked: &mut bool, label: &str) -> egui::Response {
    let indicator = egui::Id::new("menu_checkbox");
    let size = Vec2::splat(ui.spacing().icon_width);
    // Match the visible inset from the popup border to the checkbox.
    let gap = f32::from(ui.spacing().menu_margin.left) + ui.spacing().button_padding.x;
    let row = egui::Button::new((egui::Atom::custom(indicator, size), label))
        .gap(gap)
        .atom_ui(ui);
    let slot = row.rect(indicator);
    let mut response = row.response;
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(
            egui::WidgetType::Checkbox,
            response.enabled(),
            *checked,
            label,
        )
    });
    if let Some(slot) = slot {
        let rect = egui::Rect::from_center_size(slot.center(), size);
        let box_style = &ui.visuals().widgets.inactive;
        ui.painter().rect(
            rect,
            box_style.corner_radius,
            box_style.bg_fill,
            box_style.bg_stroke,
            egui::StrokeKind::Inside,
        );
        if *checked {
            let mark = egui::Rect::from_center_size(
                rect.center(),
                Vec2::splat(ui.spacing().icon_width_inner),
            );
            ui.painter().add(egui::Shape::line(
                vec![mark.left_center(), mark.center_bottom(), mark.right_top()],
                ui.style().interact(&response).fg_stroke,
            ));
        }
    }
    response
}

/// Give an editable value the same row padding and height as menu actions.
pub fn value_row<R>(
    ui: &mut Ui,
    label: impl Into<WidgetText>,
    width: f32,
    value: impl FnOnce(&mut Ui) -> R,
) -> InnerResponse<R> {
    let slot_id = egui::Id::new("menu_value");
    let mut atoms = egui::Atoms::new(label.into());
    atoms.push_right(egui::Atom::grow());
    atoms.push_right(egui::Atom::custom(slot_id, Vec2::new(width, 0.0)));
    let row = egui::Button::new(atoms).gap(ITEM_SPACING).atom_ui(ui);
    // Invisible/sizing passes do not paint atoms or return their custom slots.
    let inner = row.response.rect.shrink2(ui.spacing().button_padding);
    let slot = row.rect(slot_id).unwrap_or_else(|| {
        egui::Rect::from_center_size(
            egui::pos2(inner.right() - width / 2.0, inner.center().y),
            Vec2::new(width, 0.0),
        )
    });
    let slot = egui::Rect::from_center_size(slot.center(), Vec2::new(width, inner.height()));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(row.response.id)
            .max_rect(slot)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    // The enclosing row already supplies the standard item padding.
    child.spacing_mut().button_padding = Vec2::ZERO;
    child.spacing_mut().interact_size = Vec2::new(0.0, slot.height());
    child.style_mut().drag_value_text_style = TextStyle::Button;
    InnerResponse::new(value(&mut child), row.response)
}

/// Style popup contents without changing the collapsed selector's geometry.
pub fn popup_style(ctx: &egui::Context) -> egui::style::StyleModifier {
    let hover_text = crate::theme::palette(ctx).hover_text;
    egui::style::StyleModifier::new(move |style| style_popup(style, hover_text))
}

fn style_popup(style: &mut Style, hover_text: Option<egui::Color32>) {
    egui::containers::menu::menu_style(style);
    style.spacing.button_padding = Vec2::splat(f32::from(ITEM_PADDING));
    style.spacing.icon_spacing = 0.0;
    style.spacing.item_spacing.y = ITEM_SPACING;
    style.spacing.menu_margin = egui::Margin::same(OUTER_MARGIN);
    style.override_font_id = None;
    style.override_text_style = Some(TextStyle::Button);
    style.wrap_mode = Some(egui::TextWrapMode::Extend);
    let text = style.visuals.widgets.noninteractive.fg_stroke.color;
    let secondary = style.visuals.weak_text_color();
    let fill = crate::theme::TOOLBAR_HOVER_FILL;
    let radius = ITEM_CORNER_RADIUS;
    style.visuals.widgets.inactive.corner_radius = radius;
    style.visuals.selection.stroke = egui::Stroke::new(0.0, text);
    style.visuals.widgets.inactive.fg_stroke.color = secondary;
    for visuals in [
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
        &mut style.visuals.widgets.open,
    ] {
        visuals.weak_bg_fill = fill;
        visuals.bg_fill = fill;
        visuals.bg_stroke = egui::Stroke::NONE;
        visuals.fg_stroke.color = hover_text.unwrap_or(text);
        visuals.corner_radius = radius;
        visuals.expansion = 0.0;
    }
}

/// Unit selectors use compact text while retaining the canonical popup geometry.
pub fn small_popup_style(ctx: &egui::Context) -> egui::style::StyleModifier {
    let style = popup_style(ctx);
    egui::style::StyleModifier::new(move |popup| {
        style.apply(popup);
        popup.override_text_style = Some(TextStyle::Small);
    })
}

/// A divider owns only its line height; adjacent item spacing supplies the gaps.
pub fn separator(ui: &mut Ui) -> egui::Response {
    ui.add(egui::Separator::default().spacing(1.0))
}

/// A checked action keeps the shared full-row button highlight and shortcut layout.
pub fn checked_button(
    ui: &mut Ui,
    selected: bool,
    label: impl Into<WidgetText>,
    shortcut: impl Into<WidgetText>,
) -> egui::Response {
    let check = egui::Id::new("menu_check");
    let row = egui::Button::new((
        egui::Atom::custom(check, Vec2::splat(ui.spacing().icon_width)),
        label.into(),
    ))
    .shortcut_text(shortcut.into())
    .selected(selected)
    .atom_ui(ui);
    if selected && let Some(slot) = row.rect(check) {
        let mark =
            egui::Rect::from_center_size(slot.center(), Vec2::splat(ui.spacing().icon_width_inner));
        ui.painter().add(egui::Shape::line(
            vec![mark.left_center(), mark.center_bottom(), mark.right_top()],
            egui::Stroke::new(
                ui.style().interact(&row.response).fg_stroke.width,
                ui.visuals().selection.stroke.color,
            ),
        ));
    }
    row.response
}

/// Fill every popup row to the measured content width, subject to a minimum.
pub fn layout<R>(ui: &mut Ui, min_width: f32, content: impl FnOnce(&mut Ui) -> R) -> R {
    let min_width = min_width.max(MIN_WIDTH);
    // The first pass has only an estimated width. On visible passes, use the
    // measured width so earlier rows fill space added by later, wider items.
    let width = if ui.is_sizing_pass() {
        min_width
    } else {
        min_width.max(ui.available_width())
    };
    ui.set_width(width);
    ui.with_layout(
        egui::Layout::top_down(egui::Align::Min).with_cross_justify(true),
        content,
    )
    .inner
}

/// A secondary-click popup with the canonical menu style, rows, and egui identity.
#[must_use = "Call .show() to display the context menu"]
pub struct ContextMenu(egui::Popup<'static>);

impl ContextMenu {
    pub fn new(response: &egui::Response) -> Self {
        Self(
            egui::Popup::context_menu(response)
                .width(MIN_WIDTH)
                .style(popup_style(&response.ctx)),
        )
    }

    /// Retain caller-owned opening guards for compound controls such as track panels.
    pub fn open_memory(mut self, state: impl Into<Option<egui::SetOpenCommand>>) -> Self {
        self.0 = self.0.open_memory(state);
        self
    }

    /// Editable menu values must retain their popup when the field is clicked.
    pub fn close_behavior(mut self, behavior: egui::PopupCloseBehavior) -> Self {
        self.0 = self.0.close_behavior(behavior);
        self
    }

    pub fn show<R>(self, content: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
        self.0.show(|ui| layout(ui, ui.available_width(), content))
    }
}

/// A selector with the canonical popup style and existing caption/size options.
#[must_use]
pub struct Dropdown {
    combo_box: ComboBox,
    small_items: bool,
    current_value: String,
}
impl Dropdown {
    /// Open an action dropdown from a custom button without changing its geometry.
    pub fn show_from_button<R>(
        button: &egui::Response,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> Option<InnerResponse<R>> {
        if !button.enabled() {
            egui::Popup::close_id(&button.ctx, egui::Popup::default_response_id(button));
            return None;
        }
        egui::Popup::menu(button)
            .width(MIN_WIDTH)
            .style(popup_style(&button.ctx))
            .show(|ui| layout(ui, ui.available_width(), content))
    }

    pub fn from_id_salt(id: impl egui::AsIdSalt) -> Self {
        Self {
            combo_box: ComboBox::from_id_salt(id),
            small_items: false,
            current_value: String::new(),
        }
    }
    /// Use Small text for unit popup items; the collapsed caption remains unchanged.
    pub fn small_items(mut self) -> Self {
        self.small_items = true;
        self
    }
    pub fn selected_text(mut self, text: impl Into<WidgetText>) -> Self {
        let text = text.into();
        self.current_value = text.text().to_owned();
        self.combo_box = self.combo_box.selected_text(text);
        self
    }
    pub fn width(mut self, width: f32) -> Self {
        self.combo_box = self.combo_box.width(width);
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.combo_box = self.combo_box.height(height);
        self
    }
    pub fn truncate(mut self) -> Self {
        self.combo_box = self.combo_box.truncate();
        self
    }
    pub fn wrap_mode(mut self, mode: egui::TextWrapMode) -> Self {
        self.combo_box = self.combo_box.wrap_mode(mode);
        self
    }
    pub fn show_ui<R>(
        self,
        ui: &mut Ui,
        content: impl FnOnce(&mut Ui) -> R,
    ) -> InnerResponse<Option<R>> {
        let style = if self.small_items {
            small_popup_style(ui.ctx())
        } else {
            popup_style(ui.ctx())
        };
        let mut result = self
            .combo_box
            .popup_style(style)
            .show_ui(ui, |ui| layout(ui, ui.available_width(), content));
        if !self.current_value.is_empty() {
            result.response = result
                .response
                .on_hover_text(&self.current_value)
                .on_disabled_hover_text(self.current_value);
        }
        result
    }
}

/// Shared band power, temporary Solo and removal actions. Hosts own settings/history.
pub fn band_context_menu(
    response: &egui::Response,
    power: &mut bool,
    solo: &mut bool,
    remove: &mut bool,
    removable: bool,
    unit_enabled: bool,
) {
    if !response.enabled() || !response.ctx.input(|i| i.focused) {
        egui::Popup::close_id(&response.ctx, egui::Popup::default_response_id(response));
        return;
    }
    ContextMenu::new(response).show(|ui| {
        band_power_action(ui, power, "Enable band", "Disable band");
        if ui
            .add_enabled_ui(unit_enabled, |ui| checked_button(ui, *solo, "Solo", ""))
            .inner
            .clicked()
        {
            *solo = !*solo;
            ui.close();
        }
        separator(ui);
        band_remove_action(ui, remove, removable, "Remove band");
    });
}

pub(crate) fn band_power_action(ui: &mut Ui, power: &mut bool, enable: &str, disable: &str) {
    if ui.button(if *power { disable } else { enable }).clicked() {
        *power = !*power;
        ui.close();
    }
}

pub(crate) fn band_remove_action(ui: &mut Ui, remove: &mut bool, removable: bool, label: &str) {
    if ui
        .add_enabled(removable, egui::Button::new(label))
        .clicked()
    {
        *remove = true;
        ui.close();
    }
}

#[cfg(test)]
#[path = "menus/context_menu_tests.rs"]
mod context_menu_tests;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn custom_button_dropdown_uses_regular_text_and_closes_when_disabled() {
        for theme in [egui::Theme::Dark, egui::Theme::Light] {
            let ctx = egui::Context::default();
            crate::fonts::configure(&ctx);
            crate::theme::configure(&ctx);
            ctx.set_theme(theme);
            ctx.all_styles_mut(|style| style.animation_time = 0.0);
            let render = |events, enabled| {
                let mut button = egui::Rect::NOTHING;
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(
                            egui::Pos2::ZERO,
                            Vec2::new(600.0, 400.0),
                        )),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        ui.style_mut().override_text_style = Some(TextStyle::Small);
                        let response = ui.add_enabled(enabled, egui::Button::new("+"));
                        button = response.rect;
                        Dropdown::show_from_button(&response, |ui| {
                            let _ = ui.button("Add audio track");
                            let _ = ui.button("Add MIDI track");
                        });
                    },
                );
                output.textures_delta.clear();
                (button, output.shapes)
            };
            let button = render(vec![], true).0;
            let point = button.center();
            let pointer = |pressed| egui::Event::PointerButton {
                pos: point,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            render(vec![egui::Event::PointerMoved(point), pointer(true)], true);
            render(vec![pointer(false)], true);
            let shapes = render(vec![], true).1;
            assert!(egui::Popup::is_any_open(&ctx));
            for label in ["Add audio track", "Add MIDI track"] {
                let text = shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(t) if t.galley.text() == label => Some(t),
                        _ => None,
                    })
                    .unwrap();
                assert_eq!(
                    text.galley.job.sections[0].format.font_id.size,
                    TextStyle::Button.resolve(&ctx.style_of(theme)).size
                );
                assert!(text.pos.y > button.bottom());
            }
            let shapes = render(vec![], false).1;
            assert!(!egui::Popup::is_any_open(&ctx));
            assert!(!shapes.iter().any(|shape| matches!(&shape.shape, egui::Shape::Text(t) if t.galley.text() == "Add audio track")));
        }
    }

    #[test]
    fn dropdown_popup_uses_requested_text_size_and_full_rows() {
        for small in [false, true] {
            for color in [egui::Theme::Dark, egui::Theme::Light] {
                let ctx = egui::Context::default();
                crate::fonts::configure(&ctx);
                crate::theme::configure(&ctx);
                ctx.set_theme(color);
                ctx.all_styles_mut(|style| style.animation_time = 0.0);
                let mut selected = 0;
                let mut button = egui::Rect::NOTHING;
                let mut render = |events| {
                    let mut output = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                Vec2::new(600.0, 500.0),
                            )),
                            events,
                            focused: true,
                            ..Default::default()
                        },
                        |ui| {
                            ui.style_mut().override_text_style = Some(TextStyle::Small);
                            let dropdown = Dropdown::from_id_salt("test");
                            let dropdown = if small {
                                dropdown.small_items()
                            } else {
                                dropdown
                            };
                            button = dropdown
                                .selected_text(egui::RichText::new("Closed").small())
                                .width(65.0)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut selected, 0, "First");
                                    ui.selectable_value(
                                        &mut selected,
                                        1,
                                        "Long dropdown item without wrapping",
                                    );
                                    ui.add_enabled_ui(false, |ui| {
                                        ui.selectable_value(&mut selected, 2, "Disabled")
                                    });
                                })
                                .response
                                .rect;
                        },
                    );
                    output.textures_delta.clear();
                    (button, output)
                };
                let (closed, _) = render(vec![]);
                let point = closed.center();
                render(vec![
                    egui::Event::PointerMoved(point),
                    egui::Event::PointerButton {
                        pos: point,
                        button: egui::PointerButton::Primary,
                        pressed: true,
                        modifiers: Default::default(),
                    },
                ]);
                render(vec![egui::Event::PointerButton {
                    pos: point,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                }]);
                let (_, opened) = render(vec![]);
                for label in ["First", "Long dropdown item without wrapping", "Disabled"] {
                    let text = opened
                        .shapes
                        .iter()
                        .find_map(|shape| match &shape.shape {
                            egui::Shape::Text(t) if t.galley.text() == label => Some(t),
                            _ => None,
                        })
                        .expect("popup item");
                    assert_eq!(text.galley.rows.len(), 1);
                    assert!(
                        text.galley
                            .job
                            .sections
                            .iter()
                            .all(|s| s.format.font_id.size == if small { 11.0 } else { 13.0 })
                    );
                }
                let row = opened
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Rect(r)
                            if r.fill == crate::theme::toggle_colors(&ctx, true).0
                                && r.rect.width() >= MIN_WIDTH =>
                        {
                            Some(r)
                        }
                        _ => None,
                    })
                    .expect("full-width selected row");
                assert!(row.rect.width() > MIN_WIDTH, "long labels expand the popup");
                assert_eq!(row.corner_radius, egui::CornerRadius::same(5));
                let label = opened
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Text(text)
                            if text.galley.text() == "Long dropdown item without wrapping" =>
                        {
                            Some(egui::Rect::from_min_size(text.pos, text.galley.size()))
                        }
                        _ => None,
                    })
                    .unwrap();
                for point in [
                    label.center(),
                    egui::pos2(label.left() - 2.0, label.center().y),
                ] {
                    render(vec![egui::Event::PointerMoved(point)]);
                    let (_, hovered) = render(vec![egui::Event::PointerMoved(point)]);
                    assert!(
                        hovered.shapes.iter().any(|shape| matches!(
                            &shape.shape, egui::Shape::Rect(rect)
                                if rect.rect.contains(point) && rect.rect.width() >= MIN_WIDTH
                                    && rect.fill == crate::theme::TOOLBAR_HOVER_FILL
                                    && rect.stroke.width == 0.0 && rect.corner_radius == egui::CornerRadius::same(5)
                        )),
                        "Dropdown labels and padding must use the view-button hover color"
                    );
                }
                assert_eq!(selected, 0);
            }
        }
    }
}
