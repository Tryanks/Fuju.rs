//! Check the examples as consumers of the public API. Only include each
//! guide where its APIs exist. Desktop CI tests every feature together.

#[cfg(not(target_os = "android"))]
#[doc = include_str!("../docs/state.md")]
mod state {}

#[cfg(all(feature = "native", not(target_os = "android")))]
#[doc = include_str!("../README.md")]
mod readme {}

#[cfg(all(feature = "native", not(target_os = "android")))]
#[doc = include_str!("../docs/ui.md")]
mod ui {}

#[cfg(all(feature = "native", not(target_os = "android")))]
#[doc = include_str!("../docs/rendering.md")]
mod rendering {}

#[cfg(all(feature = "native", not(target_os = "android")))]
#[doc = include_str!("../docs/windows.md")]
mod windows {}

#[cfg(all(feature = "webview", not(target_os = "android")))]
#[doc = include_str!("../docs/webview.md")]
mod webview {}

#[cfg(all(feature = "composition", not(target_os = "android")))]
#[doc = include_str!("../docs/composition.md")]
mod composition {}

#[cfg(all(feature = "remote-web", not(target_os = "android")))]
#[doc = include_str!("../docs/remote.md")]
mod remote {}

#[cfg(all(feature = "native", target_os = "android"))]
#[doc = include_str!("../docs/android.md")]
mod android {}
