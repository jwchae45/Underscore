//! Memory that the app fills and the page reads. An answer of a command is copied on its way
//! through WebView2, which takes longer for a picture than drawing it.

use underscore_core::CoreError;
use std::sync::Arc;
use tauri::webview::PlatformWebview;
use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2Environment12, ICoreWebView2SharedBuffer, ICoreWebView2_17,
    COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY,
};
use windows_core::{Interface, HSTRING};

/// What belongs to the thread of the window and is only used there.
struct OfWindow<T>(T);

// SAFETY: another thread only carries it, see `on_window`.
unsafe impl<T> Send for OfWindow<T> {}
unsafe impl<T> Sync for OfWindow<T> {}

/// Runs `work` on the thread of the window, the only one WebView2 may be used on.
pub(crate) async fn on_window<T: Send + 'static>(
    window: &WebviewWindow,
    work: impl FnOnce(&PlatformWebview) -> windows_core::Result<T> + Send + 'static,
) -> Result<T, CoreError> {
    let (tell, mut told) = tauri::async_runtime::channel(1);
    window
        .with_webview(move |webview| {
            let _ = tell.try_send(work(&webview));
        })
        .map_err(|e| CoreError::Io(e.to_string()))?;
    let done = told.recv().await;
    done.ok_or_else(|| CoreError::Io("the window is gone".to_owned()))?
        .map_err(|e| CoreError::Io(e.to_string()))
}

pub struct SharedMemory {
    window: WebviewWindow,
    buffer: Arc<OfWindow<ICoreWebView2SharedBuffer>>,
    start: *mut u8,
    length: usize,
}

// SAFETY: `start` is memory of this process that any thread may use until the buffer is closed,
// which only `drop` does.
unsafe impl Send for SharedMemory {}
unsafe impl Sync for SharedMemory {}

impl SharedMemory {
    pub async fn new(window: &WebviewWindow, length: usize) -> Result<SharedMemory, CoreError> {
        let (buffer, start) = on_window(window, move |webview| unsafe {
            let environment: ICoreWebView2Environment12 = webview.environment().cast()?;
            let buffer = environment.CreateSharedBuffer(length as u64)?;
            let mut start = std::ptr::null_mut();
            buffer.Buffer(&mut start)?;
            Ok((OfWindow(buffer), OfWindow(start)))
        })
        .await?;
        Ok(SharedMemory {
            window: window.clone(),
            buffer: Arc::new(buffer),
            start: start.0,
            length,
        })
    }

    /// Lets the page read it. The page hears of it by the event `sharedbufferreceived`, with
    /// `about` as its `additionalData`, and has to release it.
    pub async fn post(&self, about: &serde_json::Value) -> Result<(), CoreError> {
        let buffer = self.buffer.clone();
        let about = HSTRING::from(about.to_string());
        on_window(&self.window, move |webview| unsafe {
            let page: ICoreWebView2_17 = webview.controller().CoreWebView2()?.cast()?;
            page.PostSharedBufferToScript(
                &buffer.0,
                COREWEBVIEW2_SHARED_BUFFER_ACCESS_READ_ONLY,
                &about,
            )
        })
        .await
    }
}

impl AsRef<[u8]> for SharedMemory {
    fn as_ref(&self) -> &[u8] {
        // SAFETY: WebView2 gave `length` bytes there, and the page cannot write to them.
        unsafe { std::slice::from_raw_parts(self.start, self.length) }
    }
}

impl AsMut<[u8]> for SharedMemory {
    fn as_mut(&mut self) -> &mut [u8] {
        // SAFETY: as in `as_ref`.
        unsafe { std::slice::from_raw_parts_mut(self.start, self.length) }
    }
}

impl Drop for SharedMemory {
    fn drop(&mut self) {
        let buffer = self.buffer.clone();
        let _ = self.window.with_webview(move |_| {
            let _ = unsafe { buffer.0.Close() };
        });
    }
}
