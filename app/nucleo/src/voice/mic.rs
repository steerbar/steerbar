//! El micrófono que Windows tenga como predeterminado

/// Escucha mientras `on` lo diga, sin quitarle el micrófono a los demás programas
#[cfg(all(windows, not(feature = "pretend")))]
pub fn listen(on: impl Fn() -> bool, mut heard: impl FnMut(&[f32])) -> Result<(), String> {
    use std::ptr::null_mut;
    use std::slice;
    use std::thread;
    use std::time::Duration;

    use windows::Win32::Foundation::{E_ACCESSDENIED, ERROR_NOT_FOUND};
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
    use windows::core::{Error, HRESULT};

    use super::engine::RATE;

    const FLOATS: u16 = 3; // WAVE_FORMAT_IEEE_FLOAT
    const ROOM: i64 = 5_000_000; // medio segundo, en unidades de 100 ns

    let explain = |e: Error| match e.code() {
        E_ACCESSDENIED => "Windows no deja usar el micrófono. Se cambia en Configuración › Privacidad y seguridad › Micrófono.".to_owned(),
        code if code == HRESULT::from_win32(ERROR_NOT_FOUND.0) => "No hay ningún micrófono conectado.".to_owned(),
        AUDCLNT_E_DEVICE_IN_USE => "Otro programa se ha quedado el micrófono para él solo.".to_owned(),
        AUDCLNT_E_DEVICE_INVALIDATED => "Se ha desconectado el micrófono.".to_owned(),
        _ => format!("El micrófono no responde: {e}"),
    };
    let mut run = || unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let client: IAudioClient = devices.GetDefaultAudioEndpoint(eCapture, eConsole)?.Activate(CLSCTX_ALL, None)?;
        // Windows se encarga de pasarlo a lo que pide el motor, sea como sea el micrófono
        let format = WAVEFORMATEX {
            wFormatTag: FLOATS,
            nChannels: 1,
            nSamplesPerSec: RATE as u32,
            nAvgBytesPerSec: RATE as u32 * 4,
            nBlockAlign: 4,
            wBitsPerSample: 32,
            cbSize: 0,
        };
        client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY, ROOM, 0, &format, None)?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        while on() {
            thread::sleep(Duration::from_millis(20));
            while capture.GetNextPacketSize()? > 0 {
                let (mut data, mut frames, mut flags) = (null_mut(), 0, 0);
                capture.GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    heard(&vec![0.0; frames as usize]);
                } else {
                    heard(slice::from_raw_parts(data.cast(), frames as usize));
                }
                capture.ReleaseBuffer(frames)?;
            }
        }
        client.Stop()
    };
    run().map_err(explain)
}

/// En las pruebas se usa la grabación de ejemplo, nunca el micrófono del equipo.
#[cfg(any(not(windows), feature = "pretend"))]
pub fn listen(on: impl Fn() -> bool, mut heard: impl FnMut(&[f32])) -> Result<(), String> {
    use std::time::Duration;
    use std::{env, fs, thread};

    use super::engine::RATE;

    let path = env::var_os("STEERBAR_MICROFONO").ok_or("No hay ningún micrófono conectado.")?;
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let samples: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
    let mut chunks = samples.chunks(RATE / 10);
    while on() {
        heard(chunks.next().unwrap_or(&[0.0; RATE / 10]));
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}
