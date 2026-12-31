use super::TestFlushFn;
use mirui::prelude::*;
use mirui::render::factory::{DefaultRenderer, SwRendererFactory};
use mirui::render::texture::Texture;
use mirui::surface::framebuf::FramebufSurface;
use mirui::surface::{DisplayInfo, FramebufferAccess, InputEvent};
use mirui::ui::clipboard::{ClipboardData, ClipboardDispatch, ClipboardError, ClipboardWrite};

/// Accept real MIRUI clipboard requests in memory, leaving the desktop clipboard alone.
pub struct TestSurface {
    pub pixels: FramebufSurface<TestFlushFn>,
    pub clipboard: Option<ClipboardData>,
    pub clipboard_available: bool,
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
}
