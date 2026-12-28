//! El proceso de un plugin. Sin consola, con menos prioridad que un juego, y atado a la app: si ella
//! se cierra o falla, Windows lo cierra también, con todo lo que él haya abierto.

use std::path::{Path, PathBuf};
use std::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use super::manifest::inside;

pub struct Process {
    child: Mutex<Child>,
    #[cfg(windows)]
    job: Option<job::Job>,
}

pub struct Pipes {
    pub input: ChildStdin,
    pub output: ChildStdout,
    pub errors: ChildStderr,
}

impl Process {
    pub fn open(folder: &Path, data: &Path, run: &[String]) -> Result<(Self, Pipes), String> {
        let (name, args) = run.split_first().ok_or("No dice qué programa abrir")?;
        let mut command = Command::new(find(folder, name));
        command.args(args).current_dir(folder).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // En Windows, Python escribe con otra codificación y se guarda las líneas si no se le dice nada
        command.env("PYTHONUTF8", "1").env("PYTHONUNBUFFERED", "1");
        // Y lo que compila lo dejaría en la carpeta del plugin, que parecería haber cambiado
        command.env("PYTHONPYCACHEPREFIX", data.join("python"));
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, NO_WINDOW | BELOW_NORMAL);
        let mut child = command.spawn().map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => format!("No encuentro «{name}». Puede que haya que instalarlo"),
            _ => format!("No se ha podido abrir «{name}»: {e}"),
        })?;
        let pipes = Pipes {
            input: child.stdin.take().expect("se ha pedido"),
            output: child.stdout.take().expect("se ha pedido"),
            errors: child.stderr.take().expect("se ha pedido"),
        };
        Ok((Self { #[cfg(windows)] job: job::Job::of(&child), child: Mutex::new(child) }, pipes))
    }

    /// Le da un momento para terminar él solo y, si no, lo cierra
    pub fn finish(&self, patience: Duration) {
        let start = Instant::now();
        while start.elapsed() < patience {
            if self.lock().try_wait().is_ok_and(|done| done.is_some()) {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
        self.kill();
    }

    pub fn kill(&self) {
        // Lo que haya abierto él se quedaría en marcha si solo se cerrara el primero
        #[cfg(windows)]
        if let Some(job) = &self.job {
            job.end();
        }
        let mut child = self.lock();
        let _ = child.kill();
        let _ = child.wait();
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Child> {
        self.child.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const BELOW_NORMAL: u32 = 0x4000;

/// Primero, uno de su carpeta. Si no lo hay, uno instalado en el ordenador, como `node` o `python`.
fn find(folder: &Path, name: &str) -> PathBuf {
    let own = [name.to_owned(), format!("{name}{}", std::env::consts::EXE_SUFFIX)];
    own.iter().filter_map(|name| inside(folder, name).ok()).find(|path| path.is_file()).unwrap_or_else(|| name.into())
}

#[cfg(windows)]
mod job {
    use std::os::windows::io::AsRawHandle;
    use std::process::Child;

    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
    };

    /// Mientras exista, su proceso y los que abra siguen. Al soltarlo, Windows los cierra.
    pub struct Job(HANDLE);

    // Windows deja usarlo desde cualquier hilo
    unsafe impl Send for Job {}
    unsafe impl Sync for Job {}

    impl Job {
        pub fn of(child: &Child) -> Option<Self> {
            unsafe {
                let job = Self(CreateJobObjectW(None, None).ok()?);
                let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(job.0, JobObjectExtendedLimitInformation, (&raw const limits).cast(), size_of_val(&limits) as u32).ok()?;
                AssignProcessToJobObject(job.0, HANDLE(child.as_raw_handle())).ok()?;
                Some(job)
            }
        }

        pub fn end(&self) {
            let _ = unsafe { TerminateJobObject(self.0, 1) };
        }
    }

    impl Drop for Job {
        fn drop(&mut self) {
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}
