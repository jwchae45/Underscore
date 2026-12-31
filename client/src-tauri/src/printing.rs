//! Prints the notes of a paper as the reader shows them, in a window that nobody sees.

use underscore_core::error::ErrorDto;
use underscore_core::export::PrintedNotes;
use serde::Deserialize;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tokio::sync::{oneshot, Mutex as AsyncMutex};

/// The label of the window, which `capabilities` names too.
const WINDOW: &str = "notes";
/// When the page has not answered by then, it never will.
const PATIENCE: Duration = Duration::from_secs(60);

/// What the page of the window tells once everything on it is drawn.
#[derive(Debug, Deserialize)]
pub struct DrawnNotes {
    /// The note on each sheet.
    ids: Vec<String>,
    /// The size of every sheet in CSS pixels.
    width: f64,
    height: f64,
}

type Drawn = Result<DrawnNotes, String>;

#[derive(Default)]
pub struct Printer {
    /// Held while something is printed, as there is one window for it.
    turn: AsyncMutex<()>,
    waiting: Mutex<Option<oneshot::Sender<Drawn>>>,
}

impl Printer {
    fn waiting(&self) -> std::sync::MutexGuard<'_, Option<oneshot::Sender<Drawn>>> {
        self.waiting.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn take(&self, drawn: Drawn) {
        if let Some(waiting) = self.waiting().take() {
            let _ = waiting.send(drawn);
        }
    }
}

struct Hidden(WebviewWindow);

impl Drop for Hidden {
    fn drop(&mut self) {
        let _ = self.0.destroy();
    }
}

fn failed(reason: impl ToString) -> ErrorDto {
    let reason = reason.to_string();
    ErrorDto {
        code: "printing".to_owned(),
        message: format!("the notes could not be printed: {reason}"),
        values: [("reason", reason)].into(),
    }
}

/// All notes of a paper, one on each sheet. Fails when one of them cannot be drawn whole.
pub async fn print_notes(app: &AppHandle, paper_key: &str) -> Result<PrintedNotes, ErrorDto> {
    let printer = app.state::<Printer>();
    let _turn = printer.turn.lock().await;
    let (tell, drawn) = oneshot::channel();
    *printer.waiting() = Some(tell);
    let page = WebviewUrl::App(format!("index.html?notes={paper_key}").into());
    let window = crate::window::guarded(app, WebviewWindowBuilder::new(app, WINDOW, page))
        .visible(false)
        .focused(false)
        .skip_taskbar(true)
        .build()
        .map_err(failed)?;
    let window = Hidden(window);
    let drawn = tokio::time::timeout(PATIENCE, drawn).await;
    let drawn = drawn.map_err(failed)?.map_err(failed)?.map_err(failed)?;
    let pdf = printed(&window.0, drawn.width, drawn.height).await?;
    let ids = drawn.ids;
    Ok(PrintedNotes { pdf, ids })
}

/// The page of a window as a PDF with sheets of a size in CSS pixels.
#[cfg(target_os = "linux")]
async fn printed(window: &WebviewWindow, width: f64, height: f64) -> Result<Vec<u8>, ErrorDto> {
    use gtk::glib::{self, dgettext};
    use gtk::{PageSetup, PaperSize, PrintSettings, Unit};
    use std::{cell::Cell, rc::Rc};
    use webkit2gtk::{PrintOperation, PrintOperationExt};

    const POINTS_PER_PIXEL: f64 = 72.0 / 96.0;
    let file = std::env::temp_dir().join(format!("underscore-notes-{}.pdf", std::process::id()));
    let uri = glib::filename_to_uri(&file, None).map_err(failed)?;
    let (tell, done) = oneshot::channel();
    window
        .with_webview(move |webview| {
            let settings = PrintSettings::new();
            // GTK names the printer in the language of the system.
            let printer = dgettext(Some("gtk30"), "Print to File");
            settings.set(gtk::PRINT_SETTINGS_PRINTER, Some(&printer));
            settings.set(gtk::PRINT_SETTINGS_OUTPUT_URI, Some(&uri));
            settings.set(gtk::PRINT_SETTINGS_OUTPUT_FILE_FORMAT, Some("pdf"));
            let sheet = PageSetup::new();
            let (width, height) = (width * POINTS_PER_PIXEL, height * POINTS_PER_PIXEL);
            sheet.set_paper_size(&PaperSize::new_custom(
                "note",
                "note",
                width,
                height,
                Unit::Points,
            ));
            sheet.set_top_margin(0.0, Unit::Points);
            sheet.set_bottom_margin(0.0, Unit::Points);
            sheet.set_left_margin(0.0, Unit::Points);
            sheet.set_right_margin(0.0, Unit::Points);
            let operation = PrintOperation::new(&webview.inner());
            operation.set_print_settings(&settings);
            operation.set_page_setup(&sheet);
            // Nothing else holds the operation until it ends. `finished` follows `failed` too.
            let held = Rc::new(Cell::new(Some((tell, operation.clone()))));
            let of_failed = held.clone();
            operation.connect_failed(move |_, error| {
                if let Some((tell, _)) = of_failed.take() {
                    let _ = tell.send(Err(error.to_string()));
                }
            });
            operation.connect_finished(move |_| {
                if let Some((tell, _)) = held.take() {
                    let _ = tell.send(Ok(()));
                }
            });
            operation.print();
        })
        .map_err(failed)?;
    let written = tokio::time::timeout(PATIENCE, done).await;
    let pdf = std::fs::read(&file);
    let _ = std::fs::remove_file(&file);
    written.map_err(failed)?.map_err(failed)?.map_err(failed)?;
    pdf.map_err(failed)
}

/// The page of a window as a PDF with sheets of a size in CSS pixels.
#[cfg(windows)]
async fn printed(window: &WebviewWindow, width: f64, height: f64) -> Result<Vec<u8>, ErrorDto> {
    use crate::shared_memory::on_window;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Environment6, ICoreWebView2_7,
    };
    use webview2_com::PrintToPdfCompletedHandler;
    use windows_core::{Interface, HSTRING};

    const PIXELS_PER_INCH: f64 = 96.0;
    let file = std::env::temp_dir().join(format!("underscore-notes-{}.pdf", std::process::id()));
    let path = HSTRING::from(file.as_os_str());
    let (tell, done) = oneshot::channel();
    on_window(window, move |webview| unsafe {
        let environment: ICoreWebView2Environment6 = webview.environment().cast()?;
        let settings = environment.CreatePrintSettings()?;
        settings.SetPageWidth(width / PIXELS_PER_INCH)?;
        settings.SetPageHeight(height / PIXELS_PER_INCH)?;
        settings.SetMarginTop(0.0)?;
        settings.SetMarginBottom(0.0)?;
        settings.SetMarginLeft(0.0)?;
        settings.SetMarginRight(0.0)?;
        settings.SetShouldPrintBackgrounds(true)?;
        settings.SetShouldPrintHeaderAndFooter(false)?;
        let page: ICoreWebView2_7 = webview.controller().CoreWebView2()?.cast()?;
        let handler = PrintToPdfCompletedHandler::create(Box::new(move |result, is_written| {
            let _ = tell.send(result.map(|()| is_written));
            Ok(())
        }));
        page.PrintToPdf(&path, &settings, &handler)
    })
    .await
    .map_err(failed)?;
    let written = tokio::time::timeout(PATIENCE, done).await;
    let is_written = written.map_err(failed)?.map_err(failed)?.map_err(failed)?;
    let pdf = std::fs::read(&file);
    let _ = std::fs::remove_file(&file);
    match is_written {
        true => pdf.map_err(failed),
        false => Err(failed("WebView2 wrote no file")),
    }
}

/// The page of a window as a PDF with sheets of a size in CSS pixels.
#[cfg(target_os = "macos")]
async fn printed(window: &WebviewWindow, width: f64, height: f64) -> Result<Vec<u8>, ErrorDto> {
    const POINTS_PER_PIXEL: f64 = 72.0 / 96.0;
    let size = (width * POINTS_PER_PIXEL, height * POINTS_PER_PIXEL);
    let file = std::env::temp_dir().join(format!("underscore-notes-{}.pdf", std::process::id()));
    let path = file.clone();
    let (tell, done) = oneshot::channel();
    window
        .with_webview(move |webview| {
            // SAFETY: it is the WKWebView of the window, and this runs on the main thread.
            let view = unsafe { &*webview.inner().cast() };
            // Without an answer `tell` is dropped, which ends the wait.
            let _ = mac::print(view, &path, size, tell);
        })
        .map_err(failed)?;
    let written = tokio::time::timeout(PATIENCE, done).await;
    let is_written = written.map_err(failed)?.map_err(failed)?;
    let pdf = std::fs::read(&file);
    let _ = std::fs::remove_file(&file);
    match is_written {
        true => pdf.map_err(failed),
        false => Err(failed("WebKit wrote no file")),
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use objc2::rc::Retained;
    use objc2::runtime::{NSObject, ProtocolObject};
    use objc2::{define_class, msg_send, sel, AnyThread, DefinedClass};
    use objc2_app_kit::{NSPrintInfo, NSPrintJobSavingURL, NSPrintOperation, NSPrintSaveJob};
    use objc2_foundation::{NSPoint, NSRect, NSSize, NSURL};
    use objc2_web_kit::WKWebView;
    use std::cell::Cell;
    use std::ffi::c_void;
    use std::path::Path;
    use tokio::sync::oneshot::Sender;

    define_class!(
        // SAFETY: NSObject asks nothing of its subclasses, and this one has no `Drop`.
        #[unsafe(super(NSObject))]
        #[ivars = Cell<Option<Sender<bool>>>]
        struct Listener;

        impl Listener {
            #[unsafe(method(printOperationDidRun:success:contextInfo:))]
            fn did_run(&self, _: &NSPrintOperation, is_written: bool, held: *mut c_void) {
                // SAFETY: `print` gave this listener itself, which nothing else holds until now.
                let _held = unsafe { Retained::from_raw(held.cast::<Listener>()) };
                if let Some(tell) = self.ivars().take() {
                    let _ = tell.send(is_written);
                }
            }
        }
    );

    /// Has to be called on the main thread. `size` is in points.
    pub fn print(
        view: &WKWebView,
        file: &Path,
        size: (f64, f64),
        tell: Sender<bool>,
    ) -> Option<()> {
        let window = view.window()?;
        let url = NSURL::from_file_path(file)?;
        let size = NSSize::new(size.0, size.1);
        let info = NSPrintInfo::new();
        info.setPaperSize(size);
        info.setTopMargin(0.0);
        info.setBottomMargin(0.0);
        info.setLeftMargin(0.0);
        info.setRightMargin(0.0);
        info.setHorizontallyCentered(false);
        info.setVerticallyCentered(false);
        let listener = Listener::alloc().set_ivars(Cell::new(Some(tell)));
        // SAFETY: `init` of NSObject has this signature, the value of the key is a URL as AppKit
        // wants it, and the selector is the one of the listener.
        unsafe {
            info.setJobDisposition(NSPrintSaveJob);
            info.dictionary()
                .setObject_forKey(&url, ProtocolObject::from_ref(NSPrintJobSavingURL));
            let operation = view.printOperationWithPrintInfo(&info);
            operation.setShowsPrintPanel(false);
            operation.setShowsProgressPanel(false);
            // Its view has no size of its own, and prints nothing then.
            operation.view()?.setFrame(NSRect::new(NSPoint::ZERO, size));
            let listener: Retained<Listener> = msg_send![super(listener), init];
            let held = Retained::into_raw(listener.clone()).cast();
            // `runOperation` waits on the main thread, which WebKit needs to draw the pages.
            operation.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
                &window,
                Some(&listener),
                Some(sel!(printOperationDidRun:success:contextInfo:)),
                held,
            );
        }
        Some(())
    }
}
