use super::TestFlushFn;
use mirui::prelude::*;
use mirui::render::factory::{DefaultRenderer, SwRendererFactory};
use mirui::render::texture::Texture;
use mirui::surface::framebuf::FramebufSurface;
use mirui::surface::{
    DisplayInfo, FramebufferAccess, InputEvent, WindowChromeInsets, WindowControl,
    WindowControlHost,
};
use mirui::ui::clipboard::{
    ClipboardData, ClipboardDispatch, ClipboardError, ClipboardRead, ClipboardWrite,
};
use mirui::ui::text_input::{TextInputSession, TextInputState};

/// Accept real MIRUI clipboard requests in memory, leaving the desktop clipboard alone.
pub struct TestSurface {
    pub pixels: FramebufSurface<TestFlushFn>,
    pub text_input: Option<TextInputSession>,
    pub clipboard: Option<ClipboardData>,
    pub clipboard_available: bool,
    pub chrome_insets: WindowChromeInsets,
    pub window_host: Option<WindowControlHost>,
    pub system_scheme: Option<ColorScheme>,
    pub window_theme: Option<Option<ColorScheme>>,
}

impl DefaultRenderer for TestSurface {
    type Factory = SwRendererFactory;

    fn default_renderer(&self) -> Self::Factory {
        self.pixels.default_renderer()
    }
}

impl FramebufferAccess for TestSurface {
    fn framebuffer(&mut self) -> Texture<'_> {
        self.pixels.framebuffer()
    }
}

impl Surface for TestSurface {
    fn display_info(&self) -> DisplayInfo {
        self.pixels.display_info()
    }

    fn window_control(&mut self) -> Option<WindowControl> {
        self.window_host.as_ref().map(WindowControlHost::control)
    }

    fn window_chrome_insets(&self) -> WindowChromeInsets {
        self.chrome_insets
    }

    fn color_scheme(&self) -> Option<ColorScheme> {
        self.system_scheme
    }

    fn set_window_theme(&mut self, scheme: Option<ColorScheme>) {
        self.window_theme = Some(scheme);
    }

    fn set_text_input(&mut self, state: Option<TextInputState>) {
        self.text_input = state.map(|state| state.session);
    }

    fn flush(&mut self, area: PhysicalRect) -> Result<(), mirui::render::RenderError> {
        self.pixels.flush(area)
    }

    fn poll_event(&mut self) -> Option<InputEvent> {
        self.pixels.poll_event()
    }

    fn write_clipboard(&mut self, request: ClipboardWrite) -> ClipboardDispatch {
        let result = if self.clipboard_available {
            self.clipboard = Some(request.data().clone());
            Ok(())
        } else {
            Err(ClipboardError::Unsupported)
        };
        ClipboardDispatch::Complete(request.complete(result))
    }

    fn read_clipboard(&mut self, request: ClipboardRead) -> ClipboardDispatch {
        let result = if self.clipboard_available {
            self.clipboard.clone().ok_or(ClipboardError::Unavailable)
        } else {
            Err(ClipboardError::Unsupported)
        };
        ClipboardDispatch::Complete(request.complete(result))
    }
}
