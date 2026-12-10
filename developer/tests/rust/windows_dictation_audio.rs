use super::*;

#[test]
fn dictation_term_has_a_utf8_bound_and_no_nul() {
    assert_eq!(validate_term("  listen ").unwrap(), "listen");
    assert!(validate_term("\u{2003}").is_err());
    assert!(validate_term("listen\0tail").is_err());
    assert!(validate_term(&"é".repeat(256)).is_ok());
    assert!(validate_term(&"é".repeat(257)).is_err());
}

#[test]
#[cfg(windows)]
fn sapi_languages_accept_english_and_prefer_en_us() {
    assert_eq!(sapi::language_rank("804;809"), Some(1));
    assert_eq!(sapi::language_rank("409;9"), Some(0));
    assert_eq!(sapi::language_rank("409"), Some(0));
    assert_eq!(sapi::language_rank(" 804 ; 09"), Some(1));
    assert_eq!(sapi::language_rank("804;411"), None);
}

#[test]
#[cfg(windows)]
#[ignore = "requires a system-installed Microsoft English desktop SAPI voice"]
fn native_english_sapi_generates_non_silent_pcm() {
    use base64::{engine::general_purpose::STANDARD, Engine as _};

    let encoded = synthesize("environment").expect("local English SAPI audio");
    let wave = STANDARD.decode(&encoded).expect("bare base64");
    assert_eq!(&wave[0..4], b"RIFF");
    assert_eq!(&wave[8..16], b"WAVEfmt ");
    assert_eq!(&wave[36..40], b"data");
    assert_eq!(
        u32::from_le_bytes(wave[4..8].try_into().unwrap()) as usize + 8,
        wave.len()
    );
    assert_eq!(
        u32::from_le_bytes(wave[40..44].try_into().unwrap()) as usize + 44,
        wave.len()
    );
    let peak = wave[44..]
        .chunks_exact(2)
        .map(|sample| i16::from_le_bytes(sample.try_into().unwrap()).unsigned_abs())
        .max()
        .unwrap();
    assert!(peak > 100, "speech must contain usable samples");
    eprintln!("SAPI WAV {} bytes, PCM peak {peak}", wave.len());
}

#[test]
#[cfg(not(windows))]
fn no_sapi_fallback_returns_no_audio() {
    assert!(synthesize("environment").is_none());
}
