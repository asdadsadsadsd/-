
use std::{future::Future, sync::OnceLock};

use tokio::runtime::{Builder, Runtime};

static RUNTIME: OnceLock<Result<Runtime, String>> = OnceLock::new();

fn runtime() -> Result<&'static Runtime, String> {
    RUNTIME
        .get_or_init(|| {
            Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("gpui-notes-net")
                .enable_all()
                .build()
                .map_err(|e| format!("no se pudo iniciar el runtime de red: {e}"))
        })
        .as_ref()
        .map_err(|e| e.clone())
}

pub async fn run<F, T>(fut: F) -> Result<T, String>
where
    F: Future<Output = Result<T, String>> + Send + 'static,
    T: Send + 'static,
{
    let handle = runtime()?.spawn(fut);
    match handle.await {
        Ok(result) => result,
        Err(e) => Err(format!("la tarea de red se interrumpió: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn run_funciona_desde_un_ejecutor_que_no_es_tokio() {
        let r = futures::executor::block_on(run(async {
            tokio::time::sleep(Duration::from_millis(10)).await;
            Ok::<_, String>(42)
        }));
        assert_eq!(r, Ok(42));
    }

    #[test]
    fn run_propaga_los_errores() {
        let r: Result<(), String> =
            futures::executor::block_on(run(async { Err("falló".to_string()) }));
        assert_eq!(r, Err("falló".to_string()));
    }
}
