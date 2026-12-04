//! Speechmatics: dictation audio sent to the Realtime API as it is spoken
//! ([`realtime`], over [`websocket`]), and the Batch API for a clip a session
//! could not transcribe.

use std::io::{Cursor, Write};
use std::time::Duration;

use serde_json::{Value, json};

pub(crate) mod realtime;
pub(crate) mod websocket;

const JOBS: &str = "https://eu1.asr.api.speechmatics.com/v2/jobs/";
const TRANSLATION_LANGUAGES: &str = "bg ca cmn cs da de el es et fi fr gl hi hr hu id it ja ko lt lv ms nl no pl pt ro ru sk sl sv tr uk vi";
pub(crate) const MODELS: &[&str] = &["enhanced", "standard", "melia-1", "oak-1"];
pub(crate) const LANGUAGES: &[(&str, &str)] = &[
    ("en", "English"),
    ("ar", "Arabic"),
    ("ar_en", "Arabic / English"),
    ("ba", "Bashkir"),
    ("eu", "Basque"),
    ("be", "Belarusian"),
    ("bn", "Bengali"),
    ("bg", "Bulgarian"),
    ("yue", "Cantonese"),
    ("ca", "Catalan"),
    ("hr", "Croatian"),
    ("cs", "Czech"),
    ("da", "Danish"),
    ("nl", "Dutch"),
    ("eo", "Esperanto"),
    ("et", "Estonian"),
    ("fi", "Finnish"),
    ("fr", "French"),
    ("gl", "Galician"),
    ("de", "German"),
    ("el", "Greek"),
    ("he", "Hebrew"),
    ("hi", "Hindi"),
    ("hu", "Hungarian"),
    ("id", "Indonesian"),
    ("ia", "Interlingua"),
    ("ga", "Irish"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("lv", "Latvian"),
    ("lt", "Lithuanian"),
    ("ms", "Malay"),
    ("en_ms", "Malay / English"),
    ("mt", "Maltese"),
    ("cmn", "Mandarin"),
    ("cmn_en", "Mandarin / English"),
    ("cmn_en_ms_ta", "Mandarin / English / Malay / Tamil"),
    ("mr", "Marathi"),
    ("mn", "Mongolian"),
    ("no", "Norwegian Bokmål"),
    ("nn", "Norwegian Nynorsk"),
    ("fa", "Persian"),
    ("pl", "Polish"),
    ("pt", "Portuguese"),
    ("ro", "Romanian"),
    ("ru", "Russian"),
    ("sk", "Slovakian"),
    ("sl", "Slovenian"),
    ("es", "Spanish"),
    ("sw", "Swahili"),
    ("sv", "Swedish"),
    ("tl", "Tagalog / English"),
    ("ta", "Tamil"),
    ("en_ta", "Tamil / English"),
    ("th", "Thai"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
    ("ur", "Urdu"),
    ("ug", "Uyghur"),
    ("vi", "Vietnamese"),
    ("cy", "Welsh"),
];

pub(crate) fn multilingual(model: &str) -> bool {
    matches!(model, "melia-1" | "oak-1")
}

pub(crate) fn supports_target(model: &str, source: &str, target: &str) -> bool {
    let listed = |code| {
        TRANSLATION_LANGUAGES
            .split_ascii_whitespace()
            .any(|item| item == code)
    };
    target == "off"
        || (!multilingual(model)
            && ((source == "en" && listed(target))
                || (target == "en" && listed(source))
                || (source == "no" && target == "nn")))
}

/// Whether these settings describe a recognition the API accepts: a model it
/// knows, a source language that model takes (Melia 1 and Oak 1 only `multi`),
/// and a translation pair it supports. Both the Batch job and a Realtime
/// session check it before they contact the API.
pub(crate) fn validated(model: &str, source: &str, target: &str) -> Result<(), String> {
    if !MODELS.contains(&model) {
        return Err("Choose a Speechmatics model in Settings › Labs.".into());
    }
    if !(if multilingual(model) {
        source == "multi"
    } else {
        LANGUAGES.iter().any(|(code, _)| *code == source)
    }) {
        return Err(
            "Choose a valid Speechmatics source language. Melia 1 and Oak 1 use multi.".into(),
        );
    }
    if !supports_target(model, source, target) {
        return Err(
            "Speechmatics does not support this model and translation language pair.".into(),
        );
    }
    Ok(())
}

fn job_config(model: &str, source: &str, target: &str) -> Result<Value, String> {
    validated(model, source, target)?;
    let mut config = json!({
        "type": "transcription",
        "transcription_config": {"model": model, "language": source},
    });
    if target != "off" {
        config["translation_config"] = json!({"target_languages": [target]});
    }
    Ok(config)
}

fn translated_text(transcript: &Value, target: &str) -> Result<String, String> {
    let translations = transcript["translations"].as_object();
    if let Some(parts) = translations.and_then(|languages| languages.get(target)) {
        return parts
            .as_array()
            .ok_or_else(|| "Speechmatics returned an invalid translation.".to_owned())?
            .iter()
            .map(|part| {
                part["content"]
                    .as_str()
                    .map(str::trim)
                    .ok_or_else(|| "Speechmatics returned an invalid translation.".to_owned())
            })
            .collect::<Result<Vec<_>, _>>()
            .map(|parts| parts.join(" ").trim().to_owned());
    }
    if transcript["results"].as_array().is_some_and(Vec::is_empty) {
        return Ok(String::new());
    }
    Err("Speechmatics did not return a translation.".into())
}

fn upload_body(config: &Value, samples: &[f32], boundary: &str) -> Result<Vec<u8>, String> {
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"config\"\r\n\r\n{config}\r\n\
         --{boundary}\r\nContent-Disposition: form-data; name=\"data_file\"; filename=\"dictation.wav\"\r\n\
         Content-Type: audio/wav\r\n\r\n"
    )
    .into_bytes();
    // A cursor over the WAV segment lets hound patch the header after writing.
    let mut wav = Cursor::new(Vec::new());
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: crate::dictation::PARAKEET_SAMPLE_RATE,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let encode = || "Could not encode dictation audio for Speechmatics.".to_owned();
    let mut writer = hound::WavWriter::new(&mut wav, spec).map_err(|_| encode())?;
    for &sample in samples {
        let pcm = (sample * 32768.0).clamp(-32768.0, 32767.0) as i16;
        writer.write_sample(pcm).map_err(|_| encode())?;
    }
    writer.finalize().map_err(|_| encode())?;
    body.extend(wav.into_inner());
    write!(&mut body, "\r\n--{boundary}--\r\n").map_err(|_| encode())?;
    Ok(body)
}

pub(crate) fn recognize(
    key: &str,
    model: &str,
    source: &str,
    target: &str,
    samples: &[f32],
) -> Result<String, String> {
    let config = job_config(model, source, target)?;
    let format = if target == "off" { "txt" } else { "json-v2" };
    let mut nonce = [0u8; 16];
    getrandom::fill(&mut nonce).map_err(|_| "Could not prepare the Speechmatics request.")?;
    let boundary = format!("sphex-{:032x}", u128::from_le_bytes(nonce));
    let body = upload_body(&config, samples, &boundary)?;
    let auth = zeroize::Zeroizing::new(format!("Bearer {key}"));
    let agent = super::agent(JOBS, |config| {
        config
            .max_redirects(0)
            .timeout_global(Some(Duration::from_secs(18)))
    });
    let mut response = agent
        .post(format!("{JOBS}?wait=12&format={format}"))
        .header("Authorization", auth.as_str())
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .send(body.as_slice())
        .map_err(request_error)?;
    let reply: Value = serde_json::from_str(
        &response
            .body_mut()
            .read_to_string()
            .map_err(request_error)?,
    )
    .map_err(|_| "Speechmatics returned an invalid job response.")?;
    if matches!(reply["status"].as_str(), Some("rejected" | "deleted")) {
        return Err(
            "Speechmatics rejected the dictation. Check your model and language settings.".into(),
        );
    }
    if let Some(transcript) = reply.get(format) {
        return render(transcript, target);
    }
    let id = reply["id"]
        .as_str()
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric()))
        .ok_or("Speechmatics did not return a valid job ID.")?;
    let retrieve = || {
        agent
            .get(format!("{JOBS}{id}/transcript?wait=15&format={format}"))
            .header("Authorization", auth.as_str())
            .call()
    };
    let response = match retrieve() {
        Err(ureq::Error::StatusCode(404)) => retrieve(),
        other => other,
    };
    let transcript = response
        .map_err(request_error)?
        .body_mut()
        .read_to_string()
        .map_err(request_error)?;
    if target == "off" {
        return Ok(transcript.trim().to_owned());
    }
    let reply = serde_json::from_str(&transcript)
        .map_err(|_| "Speechmatics returned an invalid transcript.")?;
    render(&reply, target)
}

fn render(transcript: &Value, target: &str) -> Result<String, String> {
    if target == "off" {
        transcript
            .as_str()
            .map(|text| text.trim().to_owned())
            .ok_or_else(|| "Speechmatics returned an invalid transcript.".into())
    } else {
        translated_text(transcript, target)
    }
}

fn request_error(error: ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(401 | 403) => {
            "Speechmatics refused the key or this model. Check Settings › Labs.".into()
        }
        ureq::Error::StatusCode(404) => "The Speechmatics transcript was not ready in time.".into(),
        ureq::Error::StatusCode(code) => format!("Speechmatics returned HTTP {code}."),
        ureq::Error::Timeout(_) => "Speechmatics timed out.".into(),
        _ => "Could not connect to Speechmatics.".into(),
    }
}

#[cfg(test)]
mod tests;
