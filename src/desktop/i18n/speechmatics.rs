//! Labs › Speechmatics labels.

#[rustfmt::skip]
pub(super) const TRANSLATIONS: &[(&str, [&str; 6])] = &[
    ("Speechmatics", ["Speechmatics", "Speechmatics", "Speechmatics", "Speechmatics", "Speechmatics", "Speechmatics"]),
    ("Send completed dictation audio to Speechmatics for transcription or translation", ["Wysyłaj nagrania dyktowania do Speechmatics w celu transkrypcji lub tłumaczenia", "将已完成的听写音频发送到 Speechmatics 进行转录或翻译", "完了した音声入力を Speechmatics に送信して文字起こしまたは翻訳します", "Sende fertige Diktataufnahmen zur Transkription oder Übersetzung an Speechmatics", "Envía las grabaciones de dictado a Speechmatics para transcribirlas o traducirlas", "Надсилати завершені записи диктування до Speechmatics для транскрипції або перекладу"]),
    ("API key", ["Klucz API", "API 密钥", "API キー", "API-Schlüssel", "Clave de API", "Ключ API"]),
    ("Source language", ["Język źródłowy", "源语言", "入力言語", "Ausgangssprache", "Idioma de origen", "Вихідна мова"]),
    ("Target language", ["Język docelowy", "目标语言", "翻訳先の言語", "Zielsprache", "Idioma de destino", "Цільова мова"]),
];

pub(super) const FRENCH: &[(&str, &str)] = &[
    ("Speechmatics", "Speechmatics"),
    (
        "Send completed dictation audio to Speechmatics for transcription or translation",
        "Envoyez les enregistrements de dictée à Speechmatics pour les transcrire ou les traduire",
    ),
    ("API key", "Clé API"),
    ("Source language", "Langue source"),
    ("Target language", "Langue cible"),
];

pub(super) const PORTUGUESE: &[(&str, &str)] = &[
    ("Speechmatics", "Speechmatics"),
    (
        "Send completed dictation audio to Speechmatics for transcription or translation",
        "Envie o áudio dos ditados concluídos ao Speechmatics para transcrição ou tradução",
    ),
    ("API key", "Chave de API"),
    ("Source language", "Idioma de origem"),
    ("Target language", "Idioma de destino"),
];

pub(super) const RUSSIAN: &[(&str, &str)] = &[
    ("Speechmatics", "Speechmatics"),
    (
        "Send completed dictation audio to Speechmatics for transcription or translation",
        "Отправлять завершённые записи диктовки в Speechmatics для расшифровки или перевода",
    ),
    ("API key", "Ключ API"),
    ("Source language", "Исходный язык"),
    ("Target language", "Целевой язык"),
];

pub(super) const HUNGARIAN: &[(&str, &str)] = &[
    ("Speechmatics", "Speechmatics"),
    (
        "Send completed dictation audio to Speechmatics for transcription or translation",
        "A befejezett diktálások hangjának küldése a Speechmatics szolgáltatásba átíráshoz vagy fordításhoz",
    ),
    ("API key", "API-kulcs"),
    ("Source language", "Forrásnyelv"),
    ("Target language", "Célnyelv"),
];

pub(super) const TURKISH: &[(&str, &str)] = &[
    ("Speechmatics", "Speechmatics"),
    (
        "Send completed dictation audio to Speechmatics for transcription or translation",
        "Tamamlanan dikte kayıtlarını yazıya dökme veya çeviri için Speechmatics'e gönder",
    ),
    ("API key", "API anahtarı"),
    ("Source language", "Kaynak dil"),
    ("Target language", "Hedef dil"),
];
