use super::*;

fn request<'a>(model: &'a str, source: &'a str, target: &'a str) -> Request<'a> {
    Request {
        model,
        source,
        target,
    }
}

#[test]
fn start_recognition_streams_mono_16khz_floats_with_partials() {
    let message = start_recognition(request("enhanced", "en", "off")).unwrap();
    assert_eq!(message["message"], "StartRecognition");
    assert_eq!(message["audio_format"]["type"], "raw");
    assert_eq!(message["audio_format"]["encoding"], "pcm_f32le");
    assert_eq!(message["audio_format"]["sample_rate"], 16_000);
    assert_eq!(message["transcription_config"]["model"], "enhanced");
    assert_eq!(message["transcription_config"]["language"], "en");
    assert_eq!(message["transcription_config"]["enable_partials"], true);
    assert!(message.get("translation_config").is_none());
}

#[test]
fn start_recognition_translates_only_when_a_target_is_chosen() {
    let translated = start_recognition(request("standard", "en", "es")).unwrap();
    assert_eq!(
        translated["translation_config"]["target_languages"][0],
        "es"
    );
    assert_eq!(translated["translation_config"]["enable_partials"], true);
    assert!(
        start_recognition(request("standard", "en", "off"))
            .unwrap()
            .get("translation_config")
            .is_none()
    );
}

#[test]
fn start_recognition_refuses_what_the_batch_job_refuses() {
    // The same validation the Batch job runs: a model the API does not know, a
    // source language a multilingual model does not take, and a pair it cannot
    // translate.
    assert!(start_recognition(request("turbo", "en", "off")).is_err());
    assert!(start_recognition(request("melia-1", "en", "off")).is_err());
    assert!(start_recognition(request("standard", "fr", "es")).is_err());
    assert_eq!(
        start_recognition(request("oak-1", "multi", "off")).unwrap()["transcription_config"]["language"],
        "multi"
    );
}

#[test]
fn multilingual_models_are_asked_for_only_what_they_take() {
    // Melia 1 and Oak 1 answer a config that names `max_delay` with an error
    // and a closed socket, so they get the three properties they support.
    let melia = start_recognition(request("melia-1", "multi", "off")).unwrap();
    let config = melia["transcription_config"].as_object().expect("a config");
    assert_eq!(config.len(), 3, "{config:?}");
    assert_eq!(melia["transcription_config"]["model"], "melia-1");
    assert_eq!(melia["transcription_config"]["language"], "multi");
    assert_eq!(melia["transcription_config"]["enable_partials"], true);
    assert!(melia["transcription_config"].get("max_delay").is_none());

    let oak = start_recognition(request("oak-1", "multi", "off")).unwrap();
    assert!(oak["transcription_config"].get("max_delay").is_none());

    // The models that do take a delay keep the short one a dictation wants.
    for model in ["enhanced", "standard"] {
        let message = start_recognition(request(model, "en", "off")).unwrap();
        assert_eq!(message["transcription_config"]["max_delay"], 1.0, "{model}");
    }
}

#[test]
fn a_release_commits_the_utterance_then_ends_the_stream() {
    assert_eq!(force_end_of_utterance()["message"], "ForceEndOfUtterance");
    let end = end_of_stream(7);
    assert_eq!(end["message"], "EndOfStream");
    assert_eq!(end["last_seq_no"], 7);
}

#[test]
fn server_messages_are_read_by_name() {
    assert_eq!(
        parse(r#"{"message":"RecognitionStarted","language_pack_info":{"word_delimiter":""}}"#),
        Event::Started {
            delimiter: String::new()
        }
    );
    assert_eq!(
        parse(r#"{"message":"RecognitionStarted"}"#),
        Event::Started {
            delimiter: " ".into()
        }
    );
    assert_eq!(
        parse(r#"{"message":"AddPartialTranscript","metadata":{"transcript":"hello wo"}}"#),
        Event::Transcript {
            text: "hello wo".into(),
            committed: false
        }
    );
    assert_eq!(
        parse(r#"{"message":"AddTranscript","metadata":{"transcript":"Hello world."}}"#),
        Event::Transcript {
            text: "Hello world.".into(),
            committed: true
        }
    );
    assert_eq!(
        parse(
            r#"{"message":"AddTranslation","results":[{"content":"Hola."},{"content":"Mundo."}]}"#
        ),
        Event::Translation {
            text: "Hola. Mundo.".into(),
            committed: true
        }
    );
    assert_eq!(
        parse(r#"{"message":"AddPartialTranslation","results":[{"content":"Hola mun"}]}"#),
        Event::Translation {
            text: "Hola mun".into(),
            committed: false
        }
    );
    assert_eq!(parse(r#"{"message":"EndOfTranscript"}"#), Event::Ended);
    assert_eq!(
        parse(r#"{"message":"Warning","type":"duration_limit_exceeded","reason":"too long"}"#),
        Event::Warning("too long".into())
    );
    assert_eq!(
        parse(r#"{"message":"Error","type":"quota_exceeded"}"#),
        Event::Failure("quota_exceeded".into())
    );
}

#[test]
fn messages_a_session_does_not_act_on_are_ignored() {
    for message in [
        r#"{"message":"AudioAdded","seq_no":1}"#,
        r#"{"message":"Info","type":"recognition_quality","quality":"broadcast"}"#,
        r#"{"message":"LanguageInfo","language":"ja","word_delimiter":""}"#,
        r#"{"message":"EndOfUtterance","metadata":{"start_time":1.2}}"#,
        r#"{"message":"SomethingNew"}"#,
        r#"{"message":"AddTranscript","metadata":{}}"#,
        r#"{"message":"AddTranslation","results":[]}"#,
        "not json at all",
        "",
    ] {
        assert_eq!(parse(message), Event::Ignored, "{message}");
    }
}

#[test]
fn committed_utterances_are_the_stable_text() {
    let mut transcript = Transcript::new(false);
    assert!(!transcript.observe(&parse(r#"{"message":"RecognitionStarted"}"#)));
    assert!(transcript.observe(&parse(
        r#"{"message":"AddPartialTranscript","metadata":{"transcript":"Hello"}}"#
    )));
    assert_eq!(
        transcript.partial(),
        Partial {
            stable: String::new(),
            tentative: "Hello".into()
        }
    );
    // An unchanged hypothesis is not a change, so the HUD is not redrawn.
    assert!(!transcript.observe(&parse(
        r#"{"message":"AddPartialTranscript","metadata":{"transcript":"Hello"}}"#
    )));
    assert!(transcript.observe(&parse(
        r#"{"message":"AddTranscript","metadata":{"transcript":"Hello world."}}"#
    )));
    assert_eq!(
        transcript.partial(),
        Partial {
            stable: "Hello world.".into(),
            tentative: String::new()
        }
    );
    assert_eq!(
        transcript.heard(),
        Heard::Committed("Hello world.".to_owned())
    );
}

#[test]
fn utterances_join_with_the_language_packs_own_delimiter() {
    let mut transcript = Transcript::new(false);
    transcript.observe(&parse(
        r#"{"message":"RecognitionStarted","language_pack_info":{"word_delimiter":""}}"#,
    ));
    transcript.observe(&parse(
        r#"{"message":"AddTranscript","metadata":{"transcript":"こんにちは"}}"#,
    ));
    transcript.observe(&parse(
        r#"{"message":"AddTranscript","metadata":{"transcript":"世界"}}"#,
    ));
    assert_eq!(
        transcript.heard(),
        Heard::Committed("こんにちは世界".to_owned())
    );

    let mut english = Transcript::new(false);
    english.observe(&parse(
        r#"{"message":"AddTranscript","metadata":{"transcript":"Hello."}}"#,
    ));
    english.observe(&parse(
        r#"{"message":"AddTranscript","metadata":{"transcript":"World."}}"#,
    ));
    assert_eq!(
        english.heard(),
        Heard::Committed("Hello. World.".to_owned())
    );
}

#[test]
fn a_translation_replaces_the_transcript() {
    let mut transcript = Transcript::new(true);
    transcript.observe(&parse(
        r#"{"message":"AddPartialTranscript","metadata":{"transcript":"Hello world"}}"#,
    ));
    assert_eq!(transcript.partial(), Partial::default());
    assert!(transcript.observe(&parse(
        r#"{"message":"AddPartialTranslation","results":[{"content":"Hola mun"}]}"#
    )));
    assert_eq!(transcript.partial().tentative, "Hola mun");
    transcript.observe(&parse(
        r#"{"message":"AddTranslation","results":[{"content":"Hola mundo."}]}"#,
    ));
    assert_eq!(
        transcript.heard(),
        Heard::Committed("Hola mundo.".to_owned())
    );
    assert_eq!(transcript.partial().stable, "Hola mundo.");
}

#[test]
fn an_uncommitted_hypothesis_is_provisional_not_committed() {
    let mut transcript = Transcript::new(false);
    assert_eq!(transcript.heard(), Heard::Nothing);
    transcript.observe(&parse(
        r#"{"message":"AddPartialTranscript","metadata":{"transcript":"yes"}}"#,
    ));
    // The server never committed it, so a failure still leaves the clip to the
    // Batch API.
    assert_eq!(transcript.heard(), Heard::Provisional("yes".to_owned()));
}

#[test]
fn a_silent_session_heard_nothing() {
    let transcript = Transcript::new(false);
    assert_eq!(transcript.heard(), Heard::Nothing);
    assert_eq!(transcript.partial(), Partial::default());
}
