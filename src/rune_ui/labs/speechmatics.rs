use rune::{El, col, row};
use rune_kit::TextInput;
use zeroize::Zeroize;

use super::super::controls::{Paint, note};
use super::super::general::quiet_select;
use super::super::lists::small_button;
use super::super::{Menu, Ui};
use crate::desktop::i18n::tr;
use crate::net::speechmatics::{LANGUAGES, MODELS, multilingual, supports_target};
use crate::windows::speechmatics::{remove_key, save_key};

const MODEL_OPTIONS: &[&str] = &["Enhanced", "Standard", "Melia 1", "Oak 1"];

pub(super) fn body(ui: &Ui, p: Paint, layer: &mut Vec<El>) -> El {
    let settings = &ui.settings.labs;
    let model = settings.speechmatics_model.as_str();
    let source = settings.speechmatics_source.as_str();
    let target = settings.speechmatics_target.as_str();
    let model_index = MODELS.iter().position(|&item| item == model).unwrap_or(0);
    let model_select = quiet_select(
        ui,
        p,
        Menu::Pick("speechmatics-model"),
        "speechmatics-model".to_owned(),
        tr("Model"),
        MODEL_OPTIONS
            .iter()
            .map(|label| (*label).to_owned())
            .collect(),
        model_index,
        |ui, index| {
            let model = MODELS[index];
            ui.update(|settings| {
                let labs = &mut settings.labs;
                if multilingual(model) {
                    labs.speechmatics_source = "multi".into();
                    labs.speechmatics_target = "off".into();
                } else if labs.speechmatics_source == "multi" {
                    labs.speechmatics_source = "en".into();
                }
                labs.speechmatics_model = model.into();
            });
        },
        layer,
    );

    let field = TextInput::new(&ui.lab_store.speechmatics_key)
        .secure()
        .label(tr("API key"))
        .placeholder(tr("API key"))
        .on_edit(|ui: &mut Ui| &mut ui.lab_store.speechmatics_key)
        .on_submit(|ui: &mut Ui, _| save(ui))
        .build(p.k)
        .key("speechmatics-key");
    let mut body = col()
        .key("speechmatics-settings")
        .gap(8.0)
        .child(field)
        .child(
            row()
                .gap(8.0)
                .child(small_button(
                    p,
                    "save-speechmatics-key",
                    tr("Save"),
                    |ui, _| save(ui),
                ))
                .child(small_button(
                    p,
                    "remove-speechmatics-key",
                    tr("Remove"),
                    |ui, _| {
                        clear_draft(ui);
                        if let Err(error) = remove_key() {
                            ui.lab_store.speechmatics_key_result = Some(Err(error));
                        }
                    },
                )),
        );
    match ui.lab_store.speechmatics_key_result {
        Some(Ok(())) => body = body.child(note("speechmatics-key-saved", tr("Saved"), p.success())),
        Some(Err(error)) => {
            body = body.child(note("speechmatics-key-error", tr(error), p.danger()))
        }
        None => {}
    }
    body = body
        .child(note("speechmatics-model-label", tr("Model"), p.muted()))
        .child(model_select);
    if multilingual(model) {
        return body;
    }

    let source_index = LANGUAGES
        .iter()
        .position(|&(code, _)| code == source)
        .unwrap_or(0);
    let source_label = tr("Source language");
    let source_select = quiet_select(
        ui,
        p,
        Menu::Pick("speechmatics-source"),
        "speechmatics-source".to_owned(),
        source_label,
        LANGUAGES.iter().map(|&(_, name)| name.to_owned()).collect(),
        source_index,
        |ui, index| {
            let (source, _) = LANGUAGES[index];
            ui.update(|settings| {
                let labs = &mut settings.labs;
                if !supports_target(&labs.speechmatics_model, source, &labs.speechmatics_target) {
                    labs.speechmatics_target = "off".into();
                }
                labs.speechmatics_source = source.into();
            });
        },
        layer,
    );
    let targets: Vec<_> = std::iter::once(("off", tr("Off")))
        .chain(
            LANGUAGES
                .iter()
                .copied()
                .filter(|&(code, _)| supports_target(model, source, code)),
        )
        .collect();
    let target_index = targets
        .iter()
        .position(|&(code, _)| code == target)
        .unwrap_or(0);
    let target_label = tr("Target language");
    let target_select = quiet_select(
        ui,
        p,
        Menu::Pick("speechmatics-target"),
        "speechmatics-target".to_owned(),
        target_label,
        targets.iter().map(|&(_, name)| name.to_owned()).collect(),
        target_index,
        move |ui, index| {
            let (target, _) = targets[index];
            ui.update(|settings| settings.labs.speechmatics_target = target.into());
        },
        layer,
    );
    body.child(note("speechmatics-source-label", source_label, p.muted()))
        .child(source_select)
        .child(note("speechmatics-target-label", target_label, p.muted()))
        .child(target_select)
}

fn save(ui: &mut Ui) {
    let result = save_key(&ui.lab_store.speechmatics_key.text);
    if result.is_ok() {
        clear_draft(ui);
    }
    ui.lab_store.speechmatics_key_result = Some(result);
}

pub(super) fn clear_draft(ui: &mut Ui) {
    ui.lab_store.speechmatics_key.text.zeroize();
    ui.lab_store.speechmatics_key = rune::TextEdit::default();
    ui.lab_store.speechmatics_key_result = None;
}
