use std::future::Future;
use std::sync::OnceLock;
use tokio::runtime::Handle;

fn handle() -> &'static Handle {
    static HANDLE: OnceLock<Handle> = OnceLock::new();
    HANDLE.get_or_init(|| {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("the background runtime must start");
        let handle = runtime.handle().clone();
        std::thread::Builder::new()
            .name("dbus".into())
            .spawn(move || runtime.block_on(std::future::pending::<()>()))
            .expect("the background thread must start");
        handle
    })
}

pub async fn on_runtime<F, T>(future: F) -> anyhow::Result<T>
where
    F: Future<Output = anyhow::Result<T>> + Send + 'static,
    T: Send + 'static,
{
    handle().spawn(future).await?
}

pub fn spawn_on_runtime<F>(future: F)
where
    F: Future<Output = ()> + Send + 'static,
{
    handle().spawn(future);
}
