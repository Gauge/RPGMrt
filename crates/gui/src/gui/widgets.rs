use super::theme::{self, TOUCH};
use super::*;

pub(super) fn dot(ui: &mut egui::Ui, colour: egui::Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(11.0, 11.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.6, colour);
    resp
}

pub(super) use super::i18n::format_count;

pub(super) fn available(
    ui: &mut egui::Ui,
    reason: Option<&str>,
    widget: impl egui::Widget,
) -> egui::Response {
    explain_disabled(ui.add_enabled(reason.is_none(), widget), reason)
}

pub(super) fn available_ui<R>(
    ui: &mut egui::Ui,
    reason: Option<&str>,
    draw: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    let response = ui.add_enabled_ui(reason.is_none(), draw);
    egui::InnerResponse::new(response.inner, explain_disabled(response.response, reason))
}

fn explain_disabled(response: egui::Response, reason: Option<&str>) -> egui::Response {
    let Some(reason) = reason else {
        return response;
    };
    assert!(
        !reason.trim().is_empty(),
        "a disabled control needs a reason"
    );
    #[cfg(any(debug_assertions, test))]
    if super::screenshots::show_disabled_tooltip(&response, reason) {
        return response;
    }
    explain_control(response, reason)
}

pub(super) fn explain_control(response: egui::Response, explanation: &str) -> egui::Response {
    if !response.ctx.input(|input| input.any_touches()) {
        return if response.enabled() {
            response.on_hover_text(explanation)
        } else {
            response.on_disabled_hover_text(explanation)
        };
    }
    // egui's long_touched() requires a clickable response. Disabled widgets
    // never receive it, so use the same press duration and drag threshold.
    let (delay, distance) = response.ctx.options(|opts| {
        let input = &opts.input_options;
        (input.max_click_duration, input.max_click_dist)
    });
    let held = response.ctx.input(|input| {
        let pointer = &input.pointer;
        let origin = pointer.press_origin()?;
        let position = pointer.interact_pos()?;
        let start = pointer.press_start_time()?;
        (pointer.primary_down()
            && response.rect.contains(origin)
            && response.rect.contains(position)
            && origin.distance(position) <= distance)
            .then_some((input.time - start, position))
    });
    if let Some((held, _)) =
        held.filter(|(_, position)| response.ctx.layer_id_at(*position) == Some(response.layer_id))
    {
        if held >= delay {
            response.show_tooltip_text(explanation);
        } else {
            response
                .ctx
                .request_repaint_after_secs((delay - held) as f32);
        }
    }
    response
}

pub(super) fn dim(s: &str) -> egui::RichText {
    egui::RichText::new(s.to_string()).weak().size(12.0)
}

pub(super) fn mono(s: &str) -> egui::RichText {
    egui::RichText::new(s.to_string()).monospace().size(12.0)
}

pub(super) fn language_combo_width(ui: &egui::Ui, label: &str) -> f32 {
    let text_w = ui.fonts(|f| {
        f.layout_no_wrap(
            label.to_owned(),
            egui::TextStyle::Button.resolve(ui.style()),
            theme::INK,
        )
        .size()
        .x
    });
    (text_w + 38.0).clamp(120.0, 220.0)
}

pub(super) fn language_display_for_combo(value: &str) -> String {
    let key = crate::lang::canonical_lang_key(value);
    let unset = value.trim().is_empty() || value.eq_ignore_ascii_case("auto");
    let supported = !unset && crate::runtime::TESTED_LANGUAGES.contains(&key.as_str());
    if unset {
        i18n::tr("widgets-language-choose")
    } else if supported {
        display_language(&key)
    } else {
        format!("{value} ⚠")
    }
}

/// The tested languages are offered directly. The same picker accepts a
/// custom name, with a visible warning when it is outside the tested set.
pub(super) fn language_combo(ui: &mut egui::Ui, id: &str, value: &mut String) {
    let key = crate::lang::canonical_lang_key(value);
    let unset = value.trim().is_empty() || value.eq_ignore_ascii_case("auto");
    let supported = !unset && crate::runtime::TESTED_LANGUAGES.contains(&key.as_str());
    let select = if unset {
        i18n::tr("widgets-language-choose")
    } else if supported {
        localized_language_name(&key)
    } else {
        format!("{value} ⚠")
    };
    let state_id = ui.make_persistent_id(("language_other", id));
    let combo_w = language_combo_width(ui, &select);
    let result = egui::ComboBox::from_id_salt(id)
        .selected_text(select)
        .width(combo_w)
        .show_ui(ui, |ui| {
            for &language in crate::runtime::TESTED_LANGUAGES {
                if ui
                    .selectable_label(!unset && key == language, localized_language_name(language))
                    .clicked()
                {
                    *value = display_language(language);
                }
            }
            ui.separator();
            let mut custom: String = ui.data_mut(|d| d.get_temp(state_id).unwrap_or_default());
            let other_hint = i18n::tr("widgets-language-other-placeholder");
            let editor = entry_field(ui, &mut custom, &other_hint, 150.0);
            if editor.lost_focus()
                && ui.input(|i| i.key_pressed(egui::Key::Enter))
                && !custom.trim().is_empty()
            {
                *value = std::mem::take(&mut custom).trim().to_owned();
                ui.memory_mut(|memory| memory.close_popup());
            }
            ui.data_mut(|d| d.insert_temp(state_id, custom));
        });
    if !supported && !unset {
        result
            .response
            .on_hover_text(i18n::tr("widgets-language-untested-tooltip"));
    }
}

pub(super) fn display_language(name: &str) -> String {
    name.split(['-', ' '])
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            chars
                .next()
                .into_iter()
                .flat_map(char::to_uppercase)
                .chain(chars)
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Interface-language display name for a game language. Config and cache keep
/// canonical English names from [`display_language`]; pickers and labels show
/// this localized name.
pub(super) fn localized_language_name(name: &str) -> String {
    let key = crate::lang::canonical_lang_key(name);
    if crate::runtime::TESTED_LANGUAGES.contains(&key.as_str()) {
        i18n::tr(&format!("language-name-{key}"))
    } else {
        display_language(name)
    }
}

/// The rows the model menu offers: the names this endpoint serves, each carrying what
/// a probe measured about it, in the order they read best.
///
/// Two things it deliberately does:
///
/// * Sorts. A server returns models in whatever order they were loaded, which makes
///   the same list look different every time it is asked, and a list that moves
///   cannot be scanned for a name.
/// * Keeps the configured name even when the endpoint does not list it, marked as
///   such. Dropping it would leave the menu displaying a model nobody chose while the
///   config still named another; and a server that resolves a name its own list omits
///   is a real setup, not a mistake for the menu to erase.
pub(super) fn model_menu(
    current: &str,
    served: &[provider::EndpointModel],
    verdicts: &[(String, Option<bool>)],
) -> Vec<(String, String)> {
    let verdict_of = |n: &str| verdicts.iter().find(|(m, _)| m == n).and_then(|(_, t)| *t);
    let mut rows: Vec<(String, String)> = served
        .iter()
        .map(|model| {
            let base = model
                .name
                .as_ref()
                .map_or_else(|| model.id.clone(), |name| format!("{name} ({})", model.id));
            let label = match (model.context_window, verdict_of(&model.id)) {
                (Some(context), Some(true)) => i18n::tr_args(
                    "widgets-model-menu-item-context-thinks",
                    &[
                        ("model", base.into()),
                        ("count", context.into()),
                        ("tokens", format_count(context).into()),
                    ],
                ),
                (Some(context), Some(false)) => i18n::tr_args(
                    "widgets-model-menu-item-context-direct",
                    &[
                        ("model", base.into()),
                        ("count", context.into()),
                        ("tokens", format_count(context).into()),
                    ],
                ),
                (Some(context), None) => i18n::tr_args(
                    "widgets-model-menu-item-context",
                    &[
                        ("model", base.into()),
                        ("count", context.into()),
                        ("tokens", format_count(context).into()),
                    ],
                ),
                (None, Some(true)) => {
                    i18n::tr_args("widgets-model-menu-item-thinks", &[("model", base.into())])
                }
                (None, Some(false)) => {
                    i18n::tr_args("widgets-model-menu-item-direct", &[("model", base.into())])
                }
                (None, None) => base,
            };
            (model.id.clone(), label)
        })
        .collect();
    rows.sort_by_key(|(_, label)| label.to_lowercase());
    let cur = current.trim();
    if !cur.is_empty() && !served.iter().any(|m| m.id == cur) {
        rows.push((
            cur.to_string(),
            i18n::tr_args("widgets-model-menu-item-unlisted", &[("model", cur.into())]),
        ));
    }
    rows
}

/// What the Model row says when the endpoint does not offer the configured name.
///
/// The two cases fail differently and must not read the same. The shipped default is
/// not a person's choice, so [`provider::resolve_model`] names a model the endpoint
/// does serve and logs it; a name somebody typed is sent verbatim, because some
/// servers accept names their own list omits, and the server's answer is the only
/// judge of that.
pub(super) fn unlisted_model_note(typed: &str, at: &str) -> String {
    let key = if typed == config::DEFAULT_MODEL {
        "widgets-model-unlisted-default"
    } else {
        "widgets-model-unlisted-custom"
    };
    i18n::tr_args(key, &[("model", typed.into()), ("endpoint", at.into())])
}

/// The model picker, fed by the endpoint rather than by a guess at popular names.
/// Like [`language_combo`] it keeps a typed field beside the menu: a menu can only
/// hold what somebody managed to list, so an endpoint that answers no `/v1/models`,
/// or a model loaded after the list was read, must still be pickable.
pub(super) fn model_combo(
    ui: &mut egui::Ui,
    value: &mut String,
    filter: &mut String,
    rows: &[(String, String)],
) -> bool {
    let chosen = if value.trim().is_empty() {
        i18n::tr("widgets-model-pick-placeholder")
    } else {
        value.clone()
    };
    let chosen_w = ui.fonts(|f| {
        f.layout_no_wrap(
            chosen.clone(),
            egui::TextStyle::Button.resolve(ui.style()),
            theme::INK,
        )
        .size()
        .x
    });
    let combo_w = (chosen_w + 38.0).clamp(300.0, 420.0);
    let before = value.clone();
    egui::ComboBox::from_id_salt("model")
        .selected_text(chosen)
        .width(combo_w)
        .show_ui(ui, |ui| {
            if rows.is_empty() {
                ui.label(dim(&i18n::tr("widgets-model-empty")));
                return;
            }
            // Measured reason for the filter box: the Ollama box this tool is used
            // against serves a hundred and six models, and a menu that has to be
            // scrolled is a menu that cannot be read. The count is shown rather than
            // left out, so a short list is never mistaken for the whole one.
            if rows.len() > 12 {
                ui.add(
                    egui::TextEdit::singleline(filter)
                        .desired_width(260.0)
                        .hint_text(i18n::tr_args(
                            "widgets-model-filter-placeholder",
                            &[
                                ("count", rows.len().into()),
                                ("formatted", format_count(rows.len()).into()),
                            ],
                        )),
                );
            }
            let q = filter.trim().to_lowercase();
            let shown: Vec<&(String, String)> = rows
                .iter()
                .filter(|(_, label)| q.is_empty() || label.to_lowercase().contains(&q))
                .collect();
            if shown.is_empty() {
                ui.label(dim(&i18n::tr_args(
                    "widgets-model-filter-no-matches",
                    &[
                        ("query", filter.trim().into()),
                        ("total", format_count(rows.len()).into()),
                    ],
                )));
            }
            for (pick, label) in shown {
                ui.selectable_value(value, pick.clone(), label.as_str());
            }
        });
    let picked = *value != before;
    if picked {
        filter.clear();
    }
    let other_hint = i18n::tr("widgets-model-other-placeholder");
    let typed = entry_field(ui, value, &other_hint, 140.0).lost_focus();
    picked || typed
}

pub(super) fn entry_field(
    ui: &mut egui::Ui,
    value: &mut String,
    hint: &str,
    width: f32,
) -> egui::Response {
    ui.add(
        egui::TextEdit::singleline(value)
            .desired_width(width)
            .min_size(egui::vec2(0.0, TOUCH))
            .hint_text(hint),
    )
}

pub(super) fn title_text(
    original: &str,
    translated: Option<&str>,
    size: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let mut append = |text: &str, color| {
        job.append(
            text,
            0.0,
            egui::TextFormat {
                color,
                font_id: egui::FontId::proportional(size),
                ..Default::default()
            },
        )
    };
    if let Some(title) = translated {
        append(title, theme::INK);
        append(" | ", theme::MUTED);
        append(original, theme::MUTED);
    } else {
        append(original, theme::INK);
    }
    job
}

pub(super) fn popup_menu(
    ui: &mut egui::Ui,
    button: egui::Button<'_>,
    preview: bool,
    width: f32,
    draw: impl FnOnce(&mut egui::Ui),
) {
    let button = ui.add(button.min_size(egui::vec2(TOUCH, TOUCH)));
    let id = button.id.with("popup");
    if button.clicked() {
        ui.memory_mut(|memory| memory.toggle_popup(id));
    }
    if preview {
        ui.memory_mut(|memory| memory.open_popup(id));
    }
    // A right-edge trigger needs room for the popup to open to its left.
    // Only its anchor moves. The hit area stays on the trigger itself.
    let mut anchor = button;
    let screen = ui.ctx().screen_rect();
    anchor.rect.min.x = anchor.rect.left().min(screen.right() - width - 12.0);
    anchor.rect.max.x = anchor.rect.min.x + width;
    egui::popup::popup_below_widget(
        ui,
        id,
        &anchor,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        draw,
    );
}

/// A settings switch whose word follows its state: "Enabled" or "Disabled".
pub(super) fn state_toggle(ui: &mut egui::Ui, value: &mut bool) -> egui::Response {
    let word = state_word(*value);
    toggle(ui, value, &word)
}

pub(super) fn state_word(on: bool) -> String {
    if on {
        i18n::tr("widgets-state-enabled")
    } else {
        i18n::tr("widgets-state-disabled")
    }
}

pub(super) fn toggle(ui: &mut egui::Ui, value: &mut bool, label: &str) -> egui::Response {
    let text =
        ui.painter()
            .layout_no_wrap(label.into(), egui::FontId::proportional(14.0), theme::INK);
    let (rect, mut response) = ui.allocate_exact_size(
        egui::vec2(44.0 + text.size().x, TOUCH),
        egui::Sense::click(),
    );
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *value, label)
    });
    let indicator = egui::Rect::from_min_size(
        egui::pos2(rect.left(), rect.center().y - 10.0),
        egui::vec2(36.0, 20.0),
    );
    let fill = if *value { theme::ACCENT } else { theme::BORDER };
    let knob = if *value {
        theme::BACKGROUND
    } else {
        theme::MUTED
    };
    let x = if *value {
        indicator.right() - 10.0
    } else {
        indicator.left() + 10.0
    };
    ui.painter().rect_filled(indicator, 10, fill);
    ui.painter()
        .circle_filled(egui::pos2(x, indicator.center().y), 7.0, knob);
    ui.painter().galley(
        egui::pos2(rect.left() + 44.0, rect.center().y - text.size().y / 2.0),
        text,
        theme::INK,
    );
    response
}
