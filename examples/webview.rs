#[cfg(not(target_os = "android"))]
fn main() -> Result<(), String> {
    fuju::native::run("Web view", |ui| {
        let window = ui.window().info();
        ui.column(|ui| {
            let title = ui.state(String::new());
            ui.text(title).padding(14.);
            ui.webview_html("<title>Local page</title><h1>Inside the browser engine</h1>")
                .grow()
                .on_web_event(move |cx, event| {
                    if let fuju::webview::WebEvent::Title(text) = event {
                        eprintln!("Page title = {text}");
                        title.set(cx, text);
                    }
                });
        })
        .fill()
        .padding_edges(window.select(|info| info.safe_area));
    })
}
#[cfg(target_os = "android")]
fn main() {
    eprintln!("The WebView example requires a supported child window host.")
}
