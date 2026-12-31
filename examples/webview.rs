#[cfg(not(target_os = "android"))]
fn main() -> Result<(), String> {
    fuju::native::run("Web view", |ui| {
        let title = ui.state(String::new());
        ui.text(title).padding(14.);
        ui.webview_html("<title>Local page</title><h1>Inside the browser engine</h1>")
            .grow()
            .on_web_event(move |cx, event| {
                if let fuju::webview::WebEvent::Title(text) = event {
                    title.set(cx, text);
                }
            });
    })
}
#[cfg(target_os = "android")]
fn main() {
    eprintln!("The WebView example requires a supported child window host.")
}
