//! Windows SAPI fallback when the WebView exposes no local English voice.

pub(crate) fn validate_term(term: &str) -> Result<&str, &'static str> {
    if term.len() > 512 || term.trim().is_empty() || term.contains('\0') {
        return Err("听写词条不能为空、包含空字符或超过 512 个 UTF-8 字节");
    }
    Ok(term.trim())
}

pub(crate) fn synthesize(term: &str) -> Option<String> {
    #[cfg(windows)]
    {
        use base64::{engine::general_purpose::STANDARD, Engine as _};
        match sapi::wave(term) {
            Ok(wave) => wave.map(|bytes| STANDARD.encode(bytes)),
            Err(error) => {
                tracing::debug!(%error, "local SAPI dictation audio unavailable");
                None
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = term;
        None
    }
}

#[cfg(windows)]
mod sapi {
    use windows::core::{w, Result, GUID, PCWSTR, PWSTR};
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::Media::Audio::{WAVEFORMATEX, WAVE_FORMAT_PCM};
    use windows::Win32::Media::Speech::{
        ISpObjectToken, ISpObjectTokenCategory, ISpStream, ISpVoice, SpObjectTokenCategory,
        SpStream, SpVoice, SPCAT_VOICES, SPF_IS_NOT_XML,
    };
    use windows::Win32::System::Com::StructuredStorage::CreateStreamOnHGlobal;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET,
    };

    const SAMPLE_RATE: u32 = 22_050;
    const FRAME_BYTES: u16 = 2;
    const MAX_PCM_BYTES: u64 = 1024 * 1024;
    // SPDFID_WaveFormatEx, published as SpeechAudioFormatGUIDWave in the SAPI SDK.
    const WAVE_FORMAT_ID: GUID = GUID::from_u128(0xc31adbae_527f_4ff5_a230_f62bb61ff70c);
    const DESKTOP_TOKENS: &str =
        "hkey_local_machine\\software\\microsoft\\speech\\voices\\tokens\\tts_ms_";

    struct Apartment;

    impl Apartment {
        fn start() -> Result<Self> {
            // The blocking worker owns all SAPI interfaces and releases them here.
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
            Ok(Self)
        }
    }

    impl Drop for Apartment {
        fn drop(&mut self) {
            // Both S_OK and S_FALSE from CoInitializeEx need CoUninitialize.
            unsafe { CoUninitialize() };
        }
    }

    fn take_string(value: PWSTR) -> String {
        if value.is_null() {
            return String::new();
        }
        // These SAPI methods return allocations owned by the caller.
        unsafe {
            let text = value.to_string().unwrap_or_default();
            CoTaskMemFree(Some(value.0.cast()));
            text
        }
    }

    pub(super) fn language_rank(value: &str) -> Option<u8> {
        value
            .split(';')
            .filter_map(|part| u16::from_str_radix(part.trim(), 16).ok())
            .filter(|id| id & 0x03ff == 0x0009)
            .map(|id| u8::from(id != 0x0409))
            .min()
    }

    fn english_voices() -> Result<Vec<(u8, ISpObjectToken)>> {
        // Restrict synthesis to Microsoft desktop voice tokens. A third-party
        // SAPI registration need not represent an offline speech engine.
        unsafe {
            let category: ISpObjectTokenCategory =
                CoCreateInstance(&SpObjectTokenCategory, None, CLSCTX_INPROC_SERVER)?;
            category.SetId(SPCAT_VOICES, false)?;
            let tokens = category.EnumTokens(PCWSTR::null(), PCWSTR::null())?;
            let mut count = 0;
            tokens.GetCount(&mut count)?;
            let mut voices = Vec::new();
            for index in 0..count {
                let found = tokens.Item(index).ok().and_then(|token| {
                    let id = take_string(token.GetId().ok()?);
                    if !id.to_ascii_lowercase().starts_with(DESKTOP_TOKENS) {
                        return None;
                    }
                    let attributes = token.OpenKey(w!("Attributes")).ok()?;
                    let vendor = take_string(attributes.GetStringValue(w!("Vendor")).ok()?);
                    if !vendor.eq_ignore_ascii_case("Microsoft") {
                        return None;
                    }
                    let language = take_string(attributes.GetStringValue(w!("Language")).ok()?);
                    language_rank(&language).map(|rank| (rank, token))
                });
                voices.extend(found);
            }
            voices.sort_by_key(|(rank, _)| *rank);
            Ok(voices)
        }
    }

    fn render(token: &ISpObjectToken, term: &[u16]) -> Result<Option<Vec<u8>>> {
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: SAMPLE_RATE,
            nAvgBytesPerSec: SAMPLE_RATE * u32::from(FRAME_BYTES),
            nBlockAlign: FRAME_BYTES,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        // Bind a managed in-memory stream before Speak. Never open a default
        // audio output or interpret escaped text as markup.
        unsafe {
            let buffer = CreateStreamOnHGlobal(HGLOBAL::default(), true)?;
            let output: ISpStream = CoCreateInstance(&SpStream, None, CLSCTX_INPROC_SERVER)?;
            output.SetBaseStream(&buffer, &WAVE_FORMAT_ID, &format)?;
            let voice: ISpVoice = CoCreateInstance(&SpVoice, None, CLSCTX_INPROC_SERVER)?;
            voice.SetVoice(token)?;
            voice.SetOutput(&output, false)?;
            voice.SetRate(-1)?;
            voice.Speak(PCWSTR(term.as_ptr()), SPF_IS_NOT_XML.0 as u32, None)?;

            let mut info = STATSTG::default();
            buffer.Stat(&mut info, STATFLAG_NONAME)?;
            if info.cbSize == 0
                || info.cbSize > MAX_PCM_BYTES
                || info.cbSize % u64::from(FRAME_BYTES) != 0
            {
                return Ok(None);
            }
            let size = info.cbSize as u32;
            let mut pcm = vec![0u8; size as usize];
            let mut count = 0;
            buffer.Seek(0, STREAM_SEEK_SET, None)?;
            buffer
                .Read(pcm.as_mut_ptr().cast(), size, Some(&mut count))
                .ok()?;
            if count != size || pcm.iter().all(|byte| *byte == 0) {
                return Ok(None);
            }
            Ok(Some(wave_file(pcm)))
        }
    }

    fn wave_file(pcm: Vec<u8>) -> Vec<u8> {
        let size = pcm.len() as u32;
        let mut wav = Vec::with_capacity(44 + pcm.len());
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + size).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        wav.extend_from_slice(&(WAVE_FORMAT_PCM as u16).to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&SAMPLE_RATE.to_le_bytes());
        wav.extend_from_slice(&(SAMPLE_RATE * u32::from(FRAME_BYTES)).to_le_bytes());
        wav.extend_from_slice(&FRAME_BYTES.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&size.to_le_bytes());
        wav.extend(pcm);
        wav
    }

    pub(super) fn wave(term: &str) -> Result<Option<Vec<u8>>> {
        let _apartment = Apartment::start()?;
        let term: Vec<_> = term.encode_utf16().chain(Some(0)).collect();
        for (_, token) in english_voices()? {
            match render(&token, &term) {
                Ok(Some(wav)) => return Ok(Some(wav)),
                Ok(None) => {}
                Err(error) => tracing::debug!(%error, "local SAPI voice could not synthesize"),
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
#[path = "../../developer/tests/rust/windows_dictation_audio.rs"]
mod tests;
