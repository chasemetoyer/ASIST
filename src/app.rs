//! App mode: the loopback UI in its own native window. tao owns the main-thread
//! run loop; the server runs on the tokio runtime's worker threads.
//!
//! macOS chrome mirrors the reference: a transparent full-size titlebar with the
//! traffic lights inset into the page's 44px titlebar strip, and a sidebar
//! material (`NSVisualEffectView`) behind a transparent WKWebView.
use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::macos::WindowBuilderExtMacOS;
use tao::window::{Theme, WindowBuilder};
use wry::{NewWindowResponse, WebViewBuilder};

/// The traffic lights' left edge sits on the sidebar's icon column.
const TRAFFIC_LIGHTS_X: f64 = 18.0;
/// Centre of the page's 44px titlebar strip.
const TRAFFIC_LIGHTS_Y: f64 = 24.0;

#[derive(Debug)]
enum UserEvent {
    Show,
    Drag,
    Zoom,
    Appearance(Option<Theme>),
}

fn open_externally(url: &str) {
    if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:") {
        let _ = std::process::Command::new("/usr/bin/open").arg(url).spawn();
    }
}

/// `token` is handed to the page through an initialization script, never over HTTP;
/// `on_exit` runs once when the window's run loop ends.
pub fn run(url: String, token: String, presence: String, on_exit: Box<dyn FnOnce()>) -> ! {
    let mut on_exit = Some(on_exit);
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let window = WindowBuilder::new()
        .with_title("Metoyer Research OS")
        .with_inner_size(LogicalSize::new(1280.0, 820.0))
        .with_min_inner_size(LogicalSize::new(720.0, 480.0))
        // Shown once the page reports ready, so it rarely flashes blank.
        .with_visible(false)
        .with_titlebar_transparent(true)
        .with_title_hidden(true)
        .with_fullsize_content_view(true)
        .with_traffic_light_inset(LogicalPosition::new(TRAFFIC_LIGHTS_X, TRAFFIC_LIGHTS_Y))
        .build(&event_loop)
        .unwrap_or_else(|e| fatal(&format!("Could not open the window: {e}")));

    let origin = url.trim_end_matches('/').to_string();
    let proxy = event_loop.create_proxy();
    let webview = WebViewBuilder::new()
        .with_url(&url)
        .with_transparent(true)
        .with_accept_first_mouse(true)
        // Both secrets are 64 hex characters, so they embed in a script literal as is.
        // The presence secret lives only in this page's memory and the server's.
        .with_initialization_script(format!(
            "window.__MROS_DESKTOP__ = true; window.__MROS_MAC_TITLEBAR__ = true; window.__MROS_TOKEN__ = \"{token}\"; window.__MROS_PRESENCE__ = \"{presence}\";"
        ))
        .with_ipc_handler(move |request| {
            let event = match request.body().as_str() {
                "page:ready" => UserEvent::Show,
                "titlebar:drag" => UserEvent::Drag,
                "titlebar:zoom" => UserEvent::Zoom,
                "appearance:system" => UserEvent::Appearance(None),
                "appearance:light" => UserEvent::Appearance(Some(Theme::Light)),
                "appearance:dark" => UserEvent::Appearance(Some(Theme::Dark)),
                // The window never runs commands on the page's behalf.
                _ => return,
            };
            let _ = proxy.send_event(event);
        })
        // Pop-ups never open inside the app; web links go to the system browser.
        .with_new_window_req_handler(|target, _features| {
            open_externally(&target);
            NewWindowResponse::Deny
        })
        .with_navigation_handler(move |target| {
            if target.starts_with(&origin) || target.starts_with("about:") {
                return true;
            }
            open_externally(&target);
            false
        })
        .build(&window)
        .unwrap_or_else(|e| fatal(&format!("Could not create the web view: {e}")));
    add_sidebar_material(&webview);

    let mut shown = false;
    let started = std::time::Instant::now();
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::WaitUntil(std::time::Instant::now() + std::time::Duration::from_millis(250));
        match event {
            Event::NewEvents(StartCause::Init) => {}
            Event::UserEvent(UserEvent::Show) if !shown => {
                window.set_visible(true);
                window.set_focus();
                shown = true;
            }
            Event::UserEvent(UserEvent::Drag) => {
                let _ = window.drag_window();
            }
            Event::UserEvent(UserEvent::Zoom) => window.set_maximized(!window.is_maximized()),
            Event::UserEvent(UserEvent::Appearance(theme)) => window.set_theme(theme),
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *control_flow = ControlFlow::Exit,
            Event::LoopDestroyed => {
                if let Some(on_exit) = on_exit.take() {
                    on_exit();
                }
            }
            _ => {}
        }
        // A page that never reports ready (a load failure) still gets a window.
        if !shown && started.elapsed() > std::time::Duration::from_secs(4) {
            window.set_visible(true);
            shown = true;
        }
        let _ = &webview;
    })
}

/// The page leaves the sidebar transparent over this view, giving it desktop vibrancy.
fn add_sidebar_material(webview: &wry::WebView) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{
        NSAutoresizingMaskOptions, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
        NSVisualEffectView, NSWindowOrderingMode,
    };
    use wry::WebViewExtMacOS;

    let Some(mtm) = MainThreadMarker::new() else { return };
    let wk = webview.webview();
    let Some(parent) = (unsafe { wk.superview() }) else { return };
    let material = NSVisualEffectView::new(mtm);
    material.setFrame(parent.bounds());
    material.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
    material.setMaterial(NSVisualEffectMaterial::Sidebar);
    material.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    material.setState(NSVisualEffectState::FollowsWindowActiveState);
    parent.addSubview_positioned_relativeTo(&material, NSWindowOrderingMode::Below, Some(&wk));
}

fn fatal(message: &str) -> ! {
    eprintln!("mros: {message}");
    std::process::exit(1)
}
