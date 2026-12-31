#import <AppKit/AppKit.h>
#import <QuartzCore/CALayer.h>

// MirUI owns the window and its delegate. Only observe this application's
// workspace window and leave normal event dispatch to its content view.
typedef struct {
    float x, y, width, height;
    const char *tip;
} SuControl;

// A paint-only face for the three standard buttons. AppKit still handles
// clicks, accessibility, inactive windows, hover glyphs and the zoom menu.
@interface SuWindowLights : NSView
@property(nonatomic) BOOL hovering;
@end

@implementation SuWindowLights
- (NSView *)hitTest:(NSPoint)point { return nil; }

- (void)refresh:(NSNotification *)note { self.needsDisplay = YES; }
- (void)mouseEntered:(NSEvent *)event { self.hovering = YES; self.needsDisplay = YES; }
- (void)mouseExited:(NSEvent *)event { self.hovering = NO; self.needsDisplay = YES; }

- (void)drawRect:(NSRect)dirty {
    if (!self.window.isKeyWindow || self.hovering) return;
    // Display P3 swatches, in the order of NSWindowButton.
    const unsigned char colors[][3] = {{231,67,64}, {230,180,61}, {91,198,95}};
    for (NSUInteger i = NSWindowCloseButton; i <= NSWindowZoomButton; i++) {
        NSButton *button = [self.window standardWindowButton:i];
        if (!button.enabled || button.hiddenOrHasHiddenAncestor) continue;
        NSRect rect = [self convertRect:button.bounds fromView:button];
        CGFloat size = MIN(NSWidth(rect), NSHeight(rect));
        NSRect circle = NSMakeRect(NSMidX(rect) - size/2, NSMidY(rect) - size/2, size, size);
        [[NSColor colorWithDisplayP3Red:colors[i][0]/255.0 green:colors[i][1]/255.0
                                  blue:colors[i][2]/255.0 alpha:1] setFill];
        [[NSBezierPath bezierPathWithOvalInRect:circle] fill];
    }
}

+ (void)attachToWindow:(NSWindow *)window {
    NSButton *close = [window standardWindowButton:NSWindowCloseButton];
    NSButton *zoom = [window standardWindowButton:NSWindowZoomButton];
    if (!close || !zoom || close.superview != zoom.superview) return;
    SuWindowLights *face = [[self alloc] initWithFrame:NSUnionRect(close.frame, zoom.frame)];
    [close.superview addSubview:face];
    face.wantsLayer = YES;
    face.layer.zPosition = 1;
    face.translatesAutoresizingMaskIntoConstraints = NO;
    [NSLayoutConstraint activateConstraints:@[
        [face.leadingAnchor constraintEqualToAnchor:close.leadingAnchor],
        [face.trailingAnchor constraintEqualToAnchor:zoom.trailingAnchor],
        [face.topAnchor constraintEqualToAnchor:close.topAnchor],
        [face.bottomAnchor constraintEqualToAnchor:close.bottomAnchor],
    ]];
    [face addTrackingArea:[[NSTrackingArea alloc] initWithRect:NSZeroRect
        options:NSTrackingMouseEnteredAndExited | NSTrackingActiveAlways | NSTrackingInVisibleRect
        owner:face userInfo:nil]];
    for (NSString *name in @[NSWindowDidBecomeKeyNotification, NSWindowDidResignKeyNotification]) {
        [NSNotificationCenter.defaultCenter addObserver:face selector:@selector(refresh:)
                                                   name:name object:window];
    }
}
@end

@interface SuTitlebar : NSObject
@property(nonatomic, weak) NSWindow *window;
@property(nonatomic) CGFloat height;
@property(nonatomic) NSArray<NSValue *> *controls;
@property(nonatomic) NSArray<NSString *> *tips;
@property(nonatomic) BOOL blocked;
@property(nonatomic) NSRect beforeFill;
@property(nonatomic) id monitor;
@end

@implementation SuTitlebar
- (BOOL)draggable:(NSEvent *)event {
    NSWindow *window = self.window;
    if (!window || event.window != window || self.blocked ||
        (window.styleMask & NSWindowStyleMaskFullScreen) ||
        (event.modifierFlags & NSEventModifierFlagControl)) return NO;
    NSView *view = window.contentView;
    NSPoint p = [view convertPoint:event.locationInWindow fromView:nil];
    if (!view.isFlipped) p.y = NSHeight(view.bounds) - p.y;
    if (p.y < 0 || p.y >= self.height) return NO;
    for (NSValue *rect in self.controls) {
        if (NSPointInRect(p, rect.rectValue)) return NO;
    }
    for (NSUInteger i = NSWindowCloseButton; i <= NSWindowZoomButton; ++i) {
        NSButton *button = [window standardWindowButton:i];
        NSPoint local = [button convertPoint:event.locationInWindow fromView:nil];
        if (NSPointInRect(local, NSInsetRect(button.bounds, -3, -3))) return NO;
    }
    return YES;
}

- (void)doubleClick {
    NSString *action = [[NSUserDefaults standardUserDefaults] stringForKey:@"AppleActionOnDoubleClick"];
    if ([action isEqualToString:@"Minimize"]) {
        [self.window performMiniaturize:nil];
    } else if ([action isEqualToString:@"Fill"]) {
        NSRect target = self.window.screen.visibleFrame;
        if (NSEqualRects(self.window.frame, target) && !NSIsEmptyRect(self.beforeFill)) {
            target = self.beforeFill;
            self.beforeFill = NSZeroRect;
        } else {
            self.beforeFill = self.window.frame;
        }
        [self.window setFrame:target display:YES animate:YES];
    } else if (![action isEqualToString:@"None"]) {
        [self.window performZoom:nil];
    }
}
@end

static SuTitlebar *bar;

bool su_install_titlebar(const char *title, float height) {
    NSWindow *window = nil;
    NSString *name = [NSString stringWithUTF8String:title];
    for (NSWindow *candidate in NSApp.windows) {
        if ([candidate.title isEqualToString:name] && candidate.contentView) {
            window = candidate;
            break;
        }
    }
    if (!window) return false;
    bar = [SuTitlebar new];
    bar.window = window;
    bar.height = height;
    window.titleVisibility = NSWindowTitleHidden;
    window.titlebarAppearsTransparent = YES;
    window.styleMask |= NSWindowStyleMaskFullSizeContentView;
    if (@available(macOS 11.0, *)) {
        window.titlebarSeparatorStyle = NSTitlebarSeparatorStyleNone;
        window.toolbarStyle = NSWindowToolbarStyleUnified;
        NSToolbar *toolbar = [[NSToolbar alloc] initWithIdentifier:@"SuWorkspace"];
        toolbar.allowsUserCustomization = NO;
        window.toolbar = toolbar;
    }
    [SuWindowLights attachToWindow:window];
    bar.monitor = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskLeftMouseDown
        handler:^NSEvent *(NSEvent *event) {
            if (![bar draggable:event]) return event;
            if (event.clickCount == 2) [bar doubleClick];
            else [bar.window performWindowDragWithEvent:event];
            return nil;
        }];
    return true;
}

void su_update_titlebar(const SuControl *items, size_t count, bool blocked) {
    NSView *view = bar.window.contentView;
    if (!view) return;
    bar.blocked = blocked;
    NSMutableArray *rects = [NSMutableArray arrayWithCapacity:count];
    NSMutableArray *tips = [NSMutableArray arrayWithCapacity:count];
    [view removeAllToolTips];
    for (size_t i = 0; i < count; i++) {
        SuControl item = items[i];
        NSRect rect = NSMakeRect(item.x, item.y, item.width, item.height);
        [rects addObject:[NSValue valueWithRect:rect]];
        if (item.tip && *item.tip) {
            NSString *tip = [NSString stringWithUTF8String:item.tip];
            [tips addObject:tip];
            if (!view.isFlipped) rect.origin.y = NSHeight(view.bounds) - NSMaxY(rect);
            [view addToolTipRect:rect owner:tip userData:NULL];
        }
    }
    bar.controls = rects;
    bar.tips = tips;
}
