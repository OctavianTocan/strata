//! Work away from the screen: on threads of its own, or in a browser between the page's other steps.

#[cfg(not(target_arch = "wasm32"))]
mod here {
    use std::future::Future;
    use tokio::runtime::{Builder, Runtime};

    pub struct Run(Runtime);

    impl Run {
        pub fn new() -> anyhow::Result<Self> {
            Ok(Self(Builder::new_multi_thread().worker_threads(3).enable_all().build()?))
        }

        pub fn spawn(&self, work: impl Future<Output = ()> + Send + 'static) {
            self.0.spawn(work);
        }

        /// Does the work before it returns.
        #[cfg(target_os = "android")]
        pub fn wait<T>(&self, work: impl Future<Output = T>) -> T {
            self.0.block_on(work)
        }
    }

    /// Something that waits for the file, and must not hold up anything else meanwhile.
    pub async fn apart<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> anyhow::Result<T> {
        Ok(tokio::task::spawn_blocking(work).await?)
    }
}

#[cfg(target_arch = "wasm32")]
mod here {
    use std::future::Future;

    pub struct Run;

    impl Run {
        pub fn new() -> anyhow::Result<Self> {
            Ok(Self)
        }

        pub fn spawn(&self, work: impl Future<Output = ()> + 'static) {
            wasm_bindgen_futures::spawn_local(work);
        }
    }

    pub async fn apart<T>(work: impl FnOnce() -> T) -> anyhow::Result<T> {
        Ok(work())
    }
}

pub use here::{Run, apart};
