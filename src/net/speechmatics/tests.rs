use super::*;

#[test]
fn translation_config_uses_the_selected_model_and_languages() {
    let config = job_config("enhanced", "en", "es").unwrap();
    assert_eq!(config["transcription_config"]["model"], "enhanced");
    assert_eq!(config["transcription_config"]["language"], "en");
    assert_eq!(config["translation_config"]["target_languages"][0], "es");
}

#[test]
fn unsupported_translation_does_not_get_submitted() {
    assert!(job_config("standard", "fr", "es").is_err());
    assert!(job_config("melia-1", "en", "es").is_err());
    assert!(job_config("oak-1", "en", "off").is_err());
    assert_eq!(
        job_config("melia-1", "multi", "off").unwrap()["transcription_config"]["language"],
        "multi"
    );
}

#[test]
fn translation_output_never_falls_back_to_source_text() {
    let reply = serde_json::json!({
        "results": [{"type": "word", "alternatives": [{"content": "Hello"}]}],
        "translations": {"es": [{"content": "Hola."}, {"content": "¿Cómo estás?"}]}
    });
    assert_eq!(translated_text(&reply, "es").unwrap(), "Hola. ¿Cómo estás?");
    assert!(translated_text(&reply, "fr").is_err());
    assert_eq!(
        translated_text(&serde_json::json!({"results": []}), "es").unwrap(),
        ""
    );
    assert!(translated_text(&serde_json::json!({}), "es").is_err());
}

#[test]
fn completed_capture_is_uploaded_as_mono_16khz_pcm() {
    let config = job_config("standard", "en", "off").unwrap();
    let body = upload_body(&config, &[-1.0, 0.0, 1.0], "fixture").unwrap();
    assert!(body.starts_with(b"--fixture\r\nContent-Disposition: form-data; name=\"config\""));
    let wav_start = body.windows(4).position(|bytes| bytes == b"RIFF").unwrap();
    let suffix = b"\r\n--fixture--\r\n";
    assert!(body.ends_with(suffix));
    let mut wav =
        hound::WavReader::new(Cursor::new(&body[wav_start..body.len() - suffix.len()])).unwrap();
    assert_eq!(wav.spec().sample_rate, 16_000);
    assert_eq!(wav.spec().channels, 1);
    let pcm = wav.samples::<i16>().collect::<Result<Vec<_>, _>>().unwrap();
    assert_eq!(pcm, [i16::MIN, 0, i16::MAX]);
}
