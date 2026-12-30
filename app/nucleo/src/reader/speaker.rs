//! El altavoz que Windows tenga como predeterminado

/// Suena mientras `on` lo diga, sin quitarle el altavoz a los demás programas. `fill` va dando lo que toca: lo
/// que ya tenga, nada si aún no está listo, o `None` cuando se ha acabado. `heard` dice cuántas muestras han
/// sonado ya, que son menos de las que se han dado. `gain` es el volumen, y se pone en las muestras: hay ordenadores
/// donde el que ofrece Windows para cada programa no hace nada.
#[cfg(all(windows, not(feature = "pretend")))]
pub fn play(on: impl Fn() -> bool, gain: impl Fn() -> f32, mut fill: impl FnMut(&mut [f32]) -> Option<usize>, mut heard: impl FnMut(u64)) -> Result<(), String> {
    use std::collections::VecDeque;
    use std::slice;
    use std::thread;
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::ERROR_NOT_FOUND;
    use windows::Win32::Media::Audio::*;
    use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
    use windows::core::{Error, HRESULT};

    use super::RATE;

    const FLOATS: u16 = 3; // WAVE_FORMAT_IEEE_FLOAT
    /// Un segundo, en unidades de 100 ns. Con un juego apretando, este proceso va el último: si solo hubiera
    /// unas décimas guardadas, se oirían cortes.
    const ROOM: i64 = 10_000_000;
    /// Al arrastrar la barra, cada cuánto se rehace lo guardado, y cuántas muestras tarda en llegar al nuevo
    const REDO: Duration = Duration::from_millis(80);
    const EASE: f32 = RATE as f32 / 100.0;

    let explain = |e: Error| match e.code() {
        code if code == HRESULT::from_win32(ERROR_NOT_FOUND.0) => "No hay ningún altavoz conectado.".to_owned(),
        AUDCLNT_E_DEVICE_IN_USE => "Otro programa se ha quedado el altavoz para él solo.".to_owned(),
        _ => format!("El altavoz no responde: {e}"),
    };
    // Cuánto se ha dado en total, contando los altavoces de antes
    let mut given = 0u64;
    let mut run = || unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let client: IAudioClient = devices.GetDefaultAudioEndpoint(eRender, eConsole)?.Activate(CLSCTX_ALL, None)?;
        // Windows se encarga de pasarlo a lo que use el altavoz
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
        let (render, size): (IAudioRenderClient, u32) = (client.GetService()?, client.GetBufferSize()?);
        // Lo guardado y sin sonar, a todo volumen
        let mut queued = VecDeque::<f32>::new();
        let (mut set, mut redone) = (gain(), Instant::now());
        let (mut started, mut over) = (false, false);
        while on() {
            let wanted = gain();
            // Si no se rehiciera lo guardado, el cambio tardaría un segundo en notarse
            if wanted != set && (!started || redone.elapsed() >= REDO) {
                if started {
                    client.Stop()?;
                    let left = client.GetCurrentPadding()?;
                    client.Reset()?;
                    queued.drain(..queued.len().saturating_sub(left as usize));
                    if left > 0 {
                        let room = slice::from_raw_parts_mut(render.GetBuffer(left)?.cast::<f32>(), left as usize);
                        for (i, (to, sample)) in room.iter_mut().zip(&queued).enumerate() {
                            *to = sample * (set + (wanted - set) * (i as f32 / EASE).min(1.0));
                        }
                        render.ReleaseBuffer(left, 0)?;
                    }
                    client.Start()?;
                }
                (set, redone) = (wanted, Instant::now());
            }
            let waiting = if started { client.GetCurrentPadding()? } else { 0 };
            queued.drain(..queued.len().saturating_sub(waiting as usize));
            if started {
                heard(given - u64::from(waiting));
            }
            if over && waiting == 0 {
                break;
            }
            let free = size - waiting;
            if !over && free > 0 {
                let room = slice::from_raw_parts_mut(render.GetBuffer(free)?.cast::<f32>(), free as usize);
                let got = fill(room);
                over = got.is_none();
                let got = got.unwrap_or(0) as u32;
                for sample in &mut room[..got as usize] {
                    queued.push_back(*sample);
                    *sample *= set;
                }
                render.ReleaseBuffer(got, 0)?;
                given += u64::from(got);
                if !started && got > 0 {
                    client.Start()?;
                    started = true;
                }
            }
            thread::sleep(Duration::from_millis(20));
        }
        // Al pararlo se calla en el acto: lo que quedaba guardado no llega a sonar
        if started { client.Stop() } else { Ok(()) }
    };
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().map_err(explain)?;
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
    }
    // Si a mitad se quitan los cascos, sigue por donde diga Windows
    let mut left = 3;
    loop {
        match run() {
            Err(e) if e.code() == AUDCLNT_E_DEVICE_INVALIDATED && left > 0 => {
                left -= 1;
                thread::sleep(Duration::from_millis(400));
            }
            done => return done.map_err(explain),
        }
    }
}

/// En las pruebas no suena nada: se guarda en un archivo, a la velocidad a la que sonaría
#[cfg(any(not(windows), feature = "pretend"))]
pub fn play(on: impl Fn() -> bool, gain: impl Fn() -> f32, mut fill: impl FnMut(&mut [f32]) -> Option<usize>, mut heard: impl FnMut(u64)) -> Result<(), String> {
    use std::io::Write;
    use std::time::Duration;
    use std::{env, fs, thread};

    use super::RATE;

    let path = env::var_os("STEERBAR_ALTAVOZ").ok_or("No hay ningún altavoz conectado.")?;
    let mut file = fs::OpenOptions::new().create(true).append(true).open(path).map_err(|e| e.to_string())?;
    let (mut room, mut given) = (vec![0f32; RATE / 50], 0);
    while on() {
        let Some(got) = fill(&mut room) else { break };
        let bytes: Vec<u8> = room[..got].iter().flat_map(|s| (s * gain()).to_le_bytes()).collect();
        file.write_all(&bytes).map_err(|e| e.to_string())?;
        given += got as u64;
        thread::sleep(Duration::from_millis(20));
        heard(given);
    }
    Ok(())
}
