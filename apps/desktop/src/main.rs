//! Mesh desktop process.
//!
//! Opens a GPUI window on a virtualized transcript. History and the live
//! token stream are synthetic; providers are not connected.

mod frame_meter;
mod transcript_view;

use gpui::{
    px, size, App, AppContext, Bounds, QuitMode, SharedString, TitlebarOptions, WindowBounds,
    WindowOptions,
};
use transcript_view::TranscriptView;

fn main() {
    gpui_platform::application()
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(|cx: &mut App| {
            let bounds = Bounds::centered(None, size(px(920.), px(760.)), cx);
            cx.open_window(
                WindowOptions {
                    focus: true,
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions {
                        title: Some(SharedString::from("Mesh")),
                        ..TitlebarOptions::default()
                    }),
                    ..Default::default()
                },
                |_window, cx| cx.new(TranscriptView::new),
            )
            .expect("open the Mesh transcript window");
            cx.activate(true);
        });
}
