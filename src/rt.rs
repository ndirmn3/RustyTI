//! The little runtime the shared async code needs. On Windows the USB thread blocks on each future;
//! in the browser they run on the page's event loop with JS timers.

use std::future::Future;
use std::time::Duration;
pub use web_time::Instant;

#[cfg(not(target_arch = "wasm32"))]
pub async fn sleep(d: Duration) {
    std::thread::sleep(d);
}

#[cfg(target_arch = "wasm32")]
pub async fn sleep(d: Duration) {
    let p = js_sys::Promise::new(&mut |resolve, _| {
        if let Some(w) = web_sys::window() {
            let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, d.as_millis().min(i32::MAX as u128) as i32);
        }
    });
    let _ = wasm_bindgen_futures::JsFuture::from(p).await;
}

/// Finishes a nusb call. On Windows it blocks (nusb's async form wants a tokio or smol runtime),
/// which is fine on the USB thread; in a browser it awaits the WebUSB promise.
#[cfg(not(target_arch = "wasm32"))]
pub async fn usb<F: nusb::MaybeFuture>(f: F) -> F::Output {
    f.wait()
}

#[cfg(target_arch = "wasm32")]
pub async fn usb<F: nusb::MaybeFuture>(f: F) -> F::Output {
    f.await
}

/// None if `d` passes before `f` finishes.
#[cfg(target_arch = "wasm32")]
pub async fn timeout<T>(d: Duration, f: impl Future<Output = T>) -> Option<T> {
    use std::task::Poll;
    let mut f = std::pin::pin!(f);
    let mut t = std::pin::pin!(sleep(d));
    std::future::poll_fn(|cx| {
        if let Poll::Ready(v) = f.as_mut().poll(cx) {
            return Poll::Ready(Some(v));
        }
        if t.as_mut().poll(cx).is_ready() {
            return Poll::Ready(None);
        }
        Poll::Pending
    })
    .await
}

#[cfg(not(target_arch = "wasm32"))]
pub fn block_on<F: Future>(f: F) -> F::Output {
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake};
    struct Unpark(std::thread::Thread);
    impl Wake for Unpark {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let waker = Arc::new(Unpark(std::thread::current())).into();
    let mut cx = Context::from_waker(&waker);
    let mut f = std::pin::pin!(f);
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park();
    }
}

/// Runs a future in the background: its own thread on Windows, the page's event loop in a browser.
/// It's built where it runs, so it needn't be Send.
#[cfg(not(target_arch = "wasm32"))]
pub fn spawn<F: Future<Output = ()> + 'static>(make: impl FnOnce() -> F + Send + 'static) {
    std::thread::spawn(move || block_on(make()));
}

#[cfg(target_arch = "wasm32")]
pub fn spawn<F: Future<Output = ()> + 'static>(make: impl FnOnce() -> F + 'static) {
    wasm_bindgen_futures::spawn_local(make());
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    #[test]
    fn block_on_runs_to_completion() {
        assert_eq!(super::block_on(async { super::sleep(std::time::Duration::from_millis(1)).await; 7 }), 7);
    }
}
