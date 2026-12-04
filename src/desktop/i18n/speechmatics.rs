//! Labs › Speechmatics labels.

#[rustfmt::skip]
pub(super) const TRANSLATIONS: &[(&str, [&str; 6])] = &[
    ("Speechmatics", ["Speechmatics", "Speechmatics", "Speechmatics", "Speechmatics", "Speechmatics", "Speechmatics"]),
    ("Stream dictation to Speechmatics as you speak: the words show while you talk, and the transcription or translation is pasted the moment you let go", ["Przesyłaj dyktando do Speechmatics w trakcie mówienia: słowa pojawiają się, gdy mówisz, a transkrypcja lub tłumaczenie jest wklejane zaraz po zwolnieniu klawisza", "边说边将听写内容实时发送到 Speechmatics：说话时即显示文字，松开按键后立即粘贴转录或翻译结果", "話しながら Speechmatics に音声入力をストリーム送信します。話している間に単語が表示され、キーを離すとすぐに文字起こしまたは翻訳が貼り付けられます", "Diktat beim Sprechen an Speechmatics streamen: Die Wörter erscheinen, während Sie sprechen, und die Transkription oder Übersetzung wird sofort nach dem Loslassen eingefügt", "Transmite el dictado a Speechmatics mientras hablas: las palabras aparecen mientras hablas y la transcripción o traducción se pega en cuanto sueltas la tecla", "Транслюйте диктування до Speechmatics під час мовлення: слова з'являються, поки ви говорите, а транскрипція чи переклад вставляється одразу після відпускання клавіші"]),
    ("API key", ["Klucz API", "API 密钥", "API キー", "API-Schlüssel", "Clave de API", "Ключ API"]),
    ("Source language", ["Język źródłowy", "源语言", "入力言語", "Ausgangssprache", "Idioma de origen", "Вихідна мова"]),
    ("Target language", ["Język docelowy", "目标语言", "翻訳先の言語", "Zielsprache", "Idioma de destino", "Цільова мова"]),
];

pub(super) const FRENCH: &[(&str, &str)] = &[
    ("Speechmatics", "Speechmatics"),
    (
        "Stream dictation to Speechmatics as you speak: the words show while you talk, and the transcription or translation is pasted the moment you let go",
        "Diffusez la dictée vers Speechmatics pendant que vous parlez : les mots s'affichent au fur et à mesure et la transcription ou la traduction est collée dès que vous relâchez la touche",
    ),
    ("API key", "Clé API"),
    ("Source language", "Langue source"),
    ("Target language", "Langue cible"),
];

pub(super) const PORTUGUESE: &[(&str, &str)] = &[
    ("Speechmatics", "Speechmatics"),
    (
        "Stream dictation to Speechmatics as you speak: the words show while you talk, and the transcription or translation is pasted the moment you let go",
        "Transmita o ditado ao Speechmatics enquanto fala: as palavras aparecem durante a fala e a transcrição ou tradução é colada assim que você solta a tecla",
    ),
    ("API key", "Chave de API"),
    ("Source language", "Idioma de origem"),
    ("Target language", "Idioma de destino"),
];

pub(super) const RUSSIAN: &[(&str, &str)] = &[
    ("Speechmatics", "Speechmatics"),
    (
        "Stream dictation to Speechmatics as you speak: the words show while you talk, and the transcription or translation is pasted the moment you let go",
        "Транслируйте диктовку в Speechmatics во время речи: слова появляются, пока вы говорите, а расшифровка или перевод вставляется сразу после отпускания клавиши",
    ),
    ("API key", "Ключ API"),
    ("Source language", "Исходный язык"),
    ("Target language", "Целевой язык"),
];

pub(super) const HUNGARIAN: &[(&str, &str)] = &[
    ("Speechmatics", "Speechmatics"),
    (
        "Stream dictation to Speechmatics as you speak: the words show while you talk, and the transcription or translation is pasted the moment you let go",
        "Streamelje a diktálást a Speechmaticsba beszéd közben: a szavak beszéd közben jelennek meg, az átírás vagy a fordítás pedig a billentyű felengedésekor azonnal beillesztődik",
    ),
    ("API key", "API-kulcs"),
    ("Source language", "Forrásnyelv"),
    ("Target language", "Célnyelv"),
];

pub(super) const TURKISH: &[(&str, &str)] = &[
    ("Speechmatics", "Speechmatics"),
    (
        "Stream dictation to Speechmatics as you speak: the words show while you talk, and the transcription or translation is pasted the moment you let go",
        "Konuşurken dikteyi Speechmatics'e akıtın: kelimeler siz konuşurken görünür ve tuşu bıraktığınız anda döküm veya çeviri yapıştırılır",
    ),
    ("API key", "API anahtarı"),
    ("Source language", "Kaynak dil"),
    ("Target language", "Hedef dil"),
];
