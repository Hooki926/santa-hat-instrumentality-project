#import <Cocoa/Cocoa.h>
#import <QuartzCore/QuartzCore.h>
#import <CoreGraphics/CoreGraphics.h>
#import <ApplicationServices/ApplicationServices.h>
#import <os/lock.h>
#include <stdint.h>
#include <stdbool.h>
#include <string.h>
#include <math.h>

typedef struct {
    int32_t left;
    int32_t top;
    int32_t right;
    int32_t bottom;
    float scale;
} ChRect;

typedef struct {
    int32_t x;
    int32_t y;
    int32_t width;
    int32_t height;
    int32_t screen_top;
    char path[512];
} ChIconItem;

typedef struct {
    float x;
    float y;
    float depth;
    float phase;
} ChFlakeSpec;

typedef struct {
    int32_t left;
    int32_t top;
    int32_t width;
    int32_t height;
    double clip_begin;
    double clip_end;
    int32_t flake_offset;
    int32_t flake_count;
} ChSnowScreen;

typedef struct {
    const char *title;
    const char *subtitle;
    const char *switch_lang;
    const char *areas;
    const char *effects;
    const char *icons;
    const char *dock;
    const char *menubar;
    const char *santa;
    const char *snow;
    const char *drift;
    const char *penguin;
    const char *background;
    const char *hint;
    const char *version;
    const char *github;
    const char *about;
    const char *start_label;
    const char *pause_label;
    const char *open_panel;
    const char *exit_app;
    const char *tray_tip;
    const char *grant_ax;
    const char *ax_granted;
} ChPanelStrings;

typedef void (*ChActionCallback)(int32_t action_id, int32_t value);
typedef void (*ChTickCallback)(void);

// Action IDs matching the Windows version where applicable:
// 1 = Start/Pause
// 2 = Desktop icons checkbox
// 3 = Dock checkbox
// 4 = Menu bar checkbox
// 5 = Snowfall checkbox
// 6 = Santa delivery checkbox
// 7 = Dock snowbank checkbox
// 8 = Skating penguin checkbox
// 9 = GitHub button
// 10 = About button
// 12 = Grant Accessibility button
// 13 = Switch language button
// 1002 = Quit

static ChActionCallback g_action_cb = NULL;
static ChTickCallback g_tick_cb = NULL;
static os_unfair_lock g_screens_lock = OS_UNFAIR_LOCK_INIT;
static ChRect g_cached_screens[32];
static int32_t g_cached_screen_count = 0;

static void refresh_cached_screens_on_main(void) {
    NSArray<NSScreen *> *screens = [NSScreen screens];
    if (screens.count == 0) return;
    CGFloat ph = screens[0].frame.size.height;
    ChRect tmp[32];
    int32_t n = (int32_t)screens.count;
    if (n > 32) n = 32;
    for (int32_t i = 0; i < n; i++) {
        NSScreen *s = screens[i];
        NSRect f = s.frame;
        tmp[i].left = (int32_t)llround(f.origin.x);
        tmp[i].top = (int32_t)llround(ph - (f.origin.y + f.size.height));
        tmp[i].right = (int32_t)llround(f.origin.x + f.size.width);
        tmp[i].bottom = (int32_t)llround(ph - f.origin.y);
        tmp[i].scale = (float)(s.backingScaleFactor > 0.0 ? s.backingScaleFactor : 1.0);
    }
    for (int32_t i = 0; i < n; i++) {
        for (int32_t j = i + 1; j < n; j++) {
            if (tmp[j].left < tmp[i].left ||
                (tmp[j].left == tmp[i].left && tmp[j].top < tmp[i].top)) {
                ChRect swap = tmp[i];
                tmp[i] = tmp[j];
                tmp[j] = swap;
            }
        }
    }
    os_unfair_lock_lock(&g_screens_lock);
    memcpy(g_cached_screens, tmp, (size_t)n * sizeof(ChRect));
    g_cached_screen_count = n;
    os_unfair_lock_unlock(&g_screens_lock);
}

static CGFloat primary_screen_height(void) {
    NSArray<NSScreen *> *screens = [NSScreen screens];
    if (screens.count > 0) {
        return screens[0].frame.size.height;
    }
    return CGDisplayBounds(CGMainDisplayID()).size.height;
}

static NSRect top_left_to_cocoa(int32_t left, int32_t top, int32_t width, int32_t height) {
    CGFloat ph = primary_screen_height();
    return NSMakeRect((CGFloat)left, ph - (CGFloat)(top + height), (CGFloat)width, (CGFloat)height);
}

static CGWindowLevel window_level_for_kind(int32_t kind) {
    switch (kind) {
        case 0: // Desktop icon hats: immediately above desktop icons, behind normal windows
            return CGWindowLevelForKey(kCGDesktopIconWindowLevelKey) + 1;
        case 1: // Dock hats
            return CGWindowLevelForKey(kCGDockWindowLevelKey) + 2;
        case 2: // Menu bar hats
            return CGWindowLevelForKey(kCGStatusWindowLevelKey) + 1;
        case 3: // Snowbank & Penguin
            return CGWindowLevelForKey(kCGDockWindowLevelKey) + 3;
        case 4: // Global snowfall
            return CGWindowLevelForKey(kCGStatusWindowLevelKey) + 2;
        case 5: // Santa sleigh / delivery hats / tossed cap
        default:
            return CGWindowLevelForKey(kCGStatusWindowLevelKey) + 3;
    }
}

static NSColor *color_rgb(uint32_t rgb, CGFloat alpha) {
    return [NSColor colorWithSRGBRed:((rgb >> 16) & 0xFF) / 255.0
                               green:((rgb >> 8) & 0xFF) / 255.0
                                blue:(rgb & 0xFF) / 255.0
                               alpha:alpha];
}

// ---------- Click-through Overlay Window ----------

@interface ChOverlayWindow : NSWindow
@end

@implementation ChOverlayWindow
- (BOOL)canBecomeKeyWindow { return NO; }
- (BOOL)canBecomeMainWindow { return NO; }
- (NSRect)constrainFrameRect:(NSRect)frameRect toScreen:(NSScreen *)screen {
    return frameRect;
}
@end

@interface ChOverlayHost : NSObject
@property (nonatomic, strong) ChOverlayWindow *window;
@property (nonatomic, strong) NSView *contentView;
@property (nonatomic, assign) int32_t levelKind;
@end

@implementation ChOverlayHost
- (instancetype)initWithLevelKind:(int32_t)kind {
    self = [super init];
    if (!self) return nil;
    _levelKind = kind;
    NSRect frame = NSMakeRect(-10000, -10000, 1, 1);
    _window = [[ChOverlayWindow alloc] initWithContentRect:frame
                                                 styleMask:NSWindowStyleMaskBorderless
                                                   backing:NSBackingStoreBuffered
                                                     defer:NO];
    _window.opaque = NO;
    _window.backgroundColor = [NSColor clearColor];
    _window.hasShadow = NO;
    _window.ignoresMouseEvents = YES;
    _window.releasedWhenClosed = NO;
    _window.hidesOnDeactivate = NO;
    _window.level = window_level_for_kind(kind);
    NSWindowCollectionBehavior behavior = NSWindowCollectionBehaviorCanJoinAllSpaces
                                        | NSWindowCollectionBehaviorStationary
                                        | NSWindowCollectionBehaviorIgnoresCycle;
    if (kind != 0) {
        behavior |= NSWindowCollectionBehaviorFullScreenAuxiliary;
    }
    _window.collectionBehavior = behavior;

    _contentView = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, 1, 1)];
    _contentView.wantsLayer = YES;
    _contentView.layer.opaque = NO;
    _contentView.layer.backgroundColor = CGColorGetConstantColor(kCGColorClear);
    _contentView.layer.contentsGravity = kCAGravityResize;
    _window.contentView = _contentView;
    return self;
}
@end

void *ch_overlay_create(int32_t level_kind) {
    @autoreleasepool {
        ChOverlayHost *host = [[ChOverlayHost alloc] initWithLevelKind:level_kind];
        return (__bridge_retained void *)host;
    }
}

void ch_overlay_set_level(void *handle, int32_t level_kind) {
    if (!handle) return;
    @autoreleasepool {
        ChOverlayHost *host = (__bridge ChOverlayHost *)handle;
        if (host.levelKind != level_kind) {
            host.levelKind = level_kind;
            host.window.level = window_level_for_kind(level_kind);
            if (host.window.isVisible) {
                [host.window orderFrontRegardless];
            }
        }
    }
}

void ch_overlay_submit(
    void *handle,
    int32_t left,
    int32_t top,
    int32_t width_pt,
    int32_t height_pt,
    const uint8_t *bgra,
    int32_t px_width,
    int32_t px_height,
    float scale
) {
    if (!handle || !bgra || width_pt <= 0 || height_pt <= 0 || px_width <= 0 || px_height <= 0) {
        return;
    }
    @autoreleasepool {
        ChOverlayHost *host = (__bridge ChOverlayHost *)handle;
        size_t bytes_per_row = (size_t)px_width * 4;
        size_t total = bytes_per_row * (size_t)px_height;
        NSData *copied = [NSData dataWithBytes:bgra length:total];
        CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)copied);
        CGColorSpaceRef cs = CGColorSpaceCreateDeviceRGB();
        CGImageRef img = CGImageCreate(
            (size_t)px_width,
            (size_t)px_height,
            8,
            32,
            bytes_per_row,
            cs,
            kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst,
            provider,
            NULL,
            false,
            kCGRenderingIntentDefault
        );
        CGColorSpaceRelease(cs);
        CGDataProviderRelease(provider);

        NSRect frame = top_left_to_cocoa(left, top, width_pt, height_pt);
        [CATransaction begin];
        [CATransaction setDisableActions:YES];
        if (!NSEqualRects(host.window.frame, frame)) {
            [host.window setFrame:frame display:NO];
            host.contentView.frame = NSMakeRect(0, 0, width_pt, height_pt);
        }
        CALayer *layer = host.contentView.layer;
        layer.contentsScale = (scale > 0.f) ? (CGFloat)scale : 1.0;
        layer.contents = (__bridge id)img;
        [CATransaction commit];
        CGImageRelease(img);

        if (!host.window.isVisible) {
            [host.window orderFrontRegardless];
        }
    }
}

void ch_overlay_destroy(void *handle) {
    if (!handle) return;
    @autoreleasepool {
        ChOverlayHost *host = (__bridge_transfer ChOverlayHost *)handle;
        [host.window orderOut:nil];
        [host.window close];
        host.window = nil;
    }
}

// ---------- GPU Composited Snowfall via Core Animation ----------

static CGImageRef create_flake_sprite(float depth) {
    uint8_t pixels[8 * 8 * 4];
    for (int i = 0; i < 64; i++) {
        float x = (float)(i % 8) - 3.5f;
        float y = (float)(i / 8) - 3.5f;
        float dist = hypotf(x, y);
        float coverage = 1.5f + 2.2f * depth - dist;
        if (coverage < 0.f) coverage = 0.f;
        if (coverage > 1.f) coverage = 1.f;
        float alpha = (95.f + depth * 145.f) * coverage / 255.f;
        // Premultiplied BGRA (warm snow #fffaf4 -> B=244, G=250, R=255)
        pixels[i * 4 + 0] = (uint8_t)lroundf(244.f * alpha);
        pixels[i * 4 + 1] = (uint8_t)lroundf(250.f * alpha);
        pixels[i * 4 + 2] = (uint8_t)lroundf(255.f * alpha);
        pixels[i * 4 + 3] = (uint8_t)lroundf(255.f * alpha);
    }
    NSData *data = [NSData dataWithBytes:pixels length:sizeof(pixels)];
    CGDataProviderRef provider = CGDataProviderCreateWithCFData((__bridge CFDataRef)data);
    CGColorSpaceRef cs = CGColorSpaceCreateDeviceRGB();
    CGImageRef img = CGImageCreate(
        8, 8, 8, 32, 32, cs,
        kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst,
        provider, NULL, true, kCGRenderingIntentDefault
    );
    CGColorSpaceRelease(cs);
    CGDataProviderRelease(provider);
    return img;
}

static CAAnimation *create_wrap_animation(NSString *keyPath, CGFloat startVal, CGFloat size, CGFloat speed) {
    double period = ((double)size + 8.0) / (double)speed;
    double remaining = ((double)size - (double)startVal) / (double)speed;
    if (remaining < 0.001) remaining = 0.001;

    CABasicAnimation *first = [CABasicAnimation animationWithKeyPath:keyPath];
    first.fromValue = @(startVal);
    first.toValue = @(size + 4.0);
    first.duration = remaining;
    first.beginTime = 0.0;
    first.timingFunction = [CAMediaTimingFunction functionWithName:kCAMediaTimingFunctionLinear];

    CABasicAnimation *loop = [CABasicAnimation animationWithKeyPath:keyPath];
    loop.fromValue = @(-4.0);
    loop.toValue = @(size + 4.0);
    loop.duration = period;
    loop.beginTime = remaining;
    loop.repeatCount = HUGE_VALF;
    loop.timingFunction = [CAMediaTimingFunction functionWithName:kCAMediaTimingFunctionLinear];

    CAAnimationGroup *group = [CAAnimationGroup animation];
    group.animations = @[first, loop];
    group.duration = 1e9;
    group.removedOnCompletion = NO;
    return group;
}

static CAAnimation *create_wind_animation(float amplitude, float freq_rad, float phase) {
    const int samples = 24;
    NSMutableArray<NSNumber *> *values = [NSMutableArray arrayWithCapacity:samples + 1];
    NSMutableArray<NSNumber *> *times = [NSMutableArray arrayWithCapacity:samples + 1];
    for (int i = 0; i <= samples; i++) {
        double u = (double)i / (double)samples;
        double val = (double)amplitude * sin((double)phase + u * 2.0 * M_PI);
        [values addObject:@(val)];
        [times addObject:@(u)];
    }
    CAKeyframeAnimation *anim = [CAKeyframeAnimation animationWithKeyPath:@"transform.translation.x"];
    anim.values = values;
    anim.keyTimes = times;
    anim.duration = (2.0 * M_PI) / (double)freq_rad;
    anim.repeatCount = HUGE_VALF;
    anim.removedOnCompletion = NO;
    return anim;
}

void *ch_snow_create(
    int32_t bounds_left,
    int32_t bounds_top,
    int32_t bounds_width,
    int32_t bounds_height,
    const ChSnowScreen *screens,
    int32_t screen_count,
    const ChFlakeSpec *flakes,
    double now_time,
    bool delivery
) {
    if (bounds_width <= 0 || bounds_height <= 0 || screen_count <= 0) return NULL;
    @autoreleasepool {
        ChOverlayHost *host = [[ChOverlayHost alloc] initWithLevelKind:4];
        NSRect frame = top_left_to_cocoa(bounds_left, bounds_top, bounds_width, bounds_height);
        [host.window setFrame:frame display:NO];
        host.contentView.frame = NSMakeRect(0, 0, bounds_width, bounds_height);

        CALayer *root = host.contentView.layer;
        root.geometryFlipped = YES; // Match top-left coordinates!
        root.masksToBounds = YES;

        // Pre-render 64 depth buckets of 8x8 snow sprites.
        CGImageRef sprites[64];
        memset(sprites, 0, sizeof(sprites));

        [CATransaction begin];
        [CATransaction setDisableActions:YES];

        CABasicAnimation *fadeIn = [CABasicAnimation animationWithKeyPath:@"opacity"];
        fadeIn.fromValue = @(0.0);
        fadeIn.toValue = @(1.0);
        fadeIn.duration = 0.55;
        fadeIn.fillMode = kCAFillModeBoth;
        [root addAnimation:fadeIn forKey:@"fadeIn"];

        for (int s = 0; s < screen_count; s++) {
            ChSnowScreen sc = screens[s];
            CALayer *field = [CALayer layer];
            field.geometryFlipped = YES;
            field.masksToBounds = YES;
            field.anchorPoint = CGPointZero;
            field.position = CGPointMake(sc.left - bounds_left, sc.top - bounds_top);
            field.bounds = CGRectMake(0, 0, sc.width, sc.height);

            if (delivery && now_time < sc.clip_end) {
                double dur = sc.clip_end - sc.clip_begin;
                if (dur < 0.01) dur = 0.01;
                double delay = sc.clip_begin - now_time;
                double initialW = (now_time > sc.clip_begin)
                    ? ((now_time - sc.clip_begin) / dur) * sc.width
                    : 0.0;
                if (delay < 0.0) delay = 0.0;

                CALayer *mask = [CALayer layer];
                mask.backgroundColor = CGColorGetConstantColor(kCGColorBlack);
                mask.anchorPoint = CGPointZero;
                mask.position = CGPointZero;
                mask.bounds = CGRectMake(0, 0, sc.width, sc.height);

                CABasicAnimation *reveal = [CABasicAnimation animationWithKeyPath:@"bounds.size.width"];
                reveal.fromValue = @(initialW);
                reveal.toValue = @(sc.width);
                reveal.beginTime = CACurrentMediaTime() + delay;
                reveal.duration = (sc.clip_end - (now_time + delay) > 0.01) ? (sc.clip_end - (now_time + delay)) : 0.01;
                reveal.fillMode = kCAFillModeBackwards;
                reveal.timingFunction = [CAMediaTimingFunction functionWithName:kCAMediaTimingFunctionLinear];
                [mask addAnimation:reveal forKey:@"reveal"];
                field.mask = mask;
            }

            for (int k = 0; k < sc.flake_count; k++) {
                ChFlakeSpec f = flakes[sc.flake_offset + k];
                int bucket = (int)lroundf(f.depth * 63.f);
                if (bucket < 0) bucket = 0;
                if (bucket > 63) bucket = 63;
                if (!sprites[bucket]) {
                    sprites[bucket] = create_flake_sprite((float)bucket / 63.f);
                }

                float amplitude = 14.f + f.depth * 25.f;
                float baseX = fmodf(f.x - amplitude * sinf(f.phase) + 4.f, (float)sc.width + 8.f);
                if (baseX < 0.f) baseX += (float)sc.width + 8.f;
                baseX -= 4.f;

                CALayer *track = [CALayer layer];
                track.bounds = CGRectMake(0, 0, 8, 8);
                track.position = CGPointMake(baseX, f.y);

                CALayer *visual = [CALayer layer];
                visual.bounds = CGRectMake(0, 0, 8, 8);
                visual.position = CGPointMake(4, 4);
                visual.contents = (__bridge id)sprites[bucket];
                visual.magnificationFilter = kCAFilterLinear;
                visual.minificationFilter = kCAFilterLinear;

                [visual addAnimation:create_wind_animation(amplitude, 0.55f + f.depth * 0.4f, f.phase)
                              forKey:@"wind"];
                [track addAnimation:create_wrap_animation(@"position.x", baseX, sc.width, 7.0)
                             forKey:@"driftX"];
                [track addAnimation:create_wrap_animation(@"position.y", f.y, sc.height, 32.0 + f.depth * 65.0)
                             forKey:@"driftY"];

                [track addSublayer:visual];
                [field addSublayer:track];
            }
            [root addSublayer:field];
        }

        [CATransaction commit];

        for (int i = 0; i < 64; i++) {
            if (sprites[i]) CGImageRelease(sprites[i]);
        }

        [host.window orderFrontRegardless];
        return (__bridge_retained void *)host;
    }
}

void ch_snow_destroy(void *handle) {
    ch_overlay_destroy(handle);
}

// ---------- Display, Cursor, Accessibility & Icon Scanning ----------

int32_t ch_get_screens(ChRect *out, int32_t max_count) {
    @autoreleasepool {
        if ([NSThread isMainThread]) {
            [NSApplication sharedApplication];
            refresh_cached_screens_on_main();
        }
        os_unfair_lock_lock(&g_screens_lock);
        int32_t cached = g_cached_screen_count;
        if (cached > 0) {
            int32_t n = cached < max_count ? cached : max_count;
            memcpy(out, g_cached_screens, (size_t)n * sizeof(ChRect));
            os_unfair_lock_unlock(&g_screens_lock);
            return n;
        }
        os_unfair_lock_unlock(&g_screens_lock);

        CGDirectDisplayID ids[32];
        uint32_t count = 0;
        if (CGGetActiveDisplayList(32, ids, &count) != kCGErrorSuccess || count == 0) {
            return 0;
        }
        int32_t n = (int32_t)count;
        if (n > max_count) n = max_count;
        for (int32_t i = 0; i < n; i++) {
            CGRect b = CGDisplayBounds(ids[i]);
            float scale = 1.0f;
            CGDisplayModeRef mode = CGDisplayCopyDisplayMode(ids[i]);
            if (mode) {
                size_t pw = CGDisplayModeGetPixelWidth(mode);
                size_t lw = CGDisplayModeGetWidth(mode);
                if (lw > 0 && pw > lw) {
                    scale = (float)pw / (float)lw;
                }
                CGDisplayModeRelease(mode);
            }
            out[i].left = (int32_t)llround(b.origin.x);
            out[i].top = (int32_t)llround(b.origin.y);
            out[i].right = (int32_t)llround(b.origin.x + b.size.width);
            out[i].bottom = (int32_t)llround(b.origin.y + b.size.height);
            out[i].scale = scale;
        }
        for (int32_t i = 0; i < n; i++) {
            for (int32_t j = i + 1; j < n; j++) {
                if (out[j].left < out[i].left ||
                    (out[j].left == out[i].left && out[j].top < out[i].top)) {
                    ChRect tmp = out[i];
                    out[i] = out[j];
                    out[j] = tmp;
                }
            }
        }
        return n;
    }
}

static int32_t screen_top_for_point(int32_t x, int32_t y, const ChRect *screens, int32_t count) {
    for (int32_t i = 0; i < count; i++) {
        if (x >= screens[i].left && x < screens[i].right &&
            y >= screens[i].top && y < screens[i].bottom) {
            return screens[i].top;
        }
    }
    return count > 0 ? screens[0].top : 0;
}

static bool point_on_any_screen(int32_t x, int32_t y, const ChRect *screens, int32_t count) {
    for (int32_t i = 0; i < count; i++) {
        if (x >= screens[i].left && x < screens[i].right &&
            y >= screens[i].top && y < screens[i].bottom) {
            return true;
        }
    }
    return false;
}

bool ch_ax_is_trusted(bool prompt) {
    @autoreleasepool {
        if (prompt) {
            NSDictionary *opts = @{(__bridge id)kAXTrustedCheckOptionPrompt: @YES};
            return AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)opts);
        }
        return AXIsProcessTrusted();
    }
}

void ch_open_accessibility_settings(void) {
    @autoreleasepool {
        NSURL *url = [NSURL URLWithString:@"x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"];
        [[NSWorkspace sharedWorkspace] openURL:url];
    }
}

bool ch_cursor_in_rect(int32_t left, int32_t top, int32_t right, int32_t bottom) {
    CGEventRef ev = CGEventCreate(NULL);
    if (!ev) return false;
    CGPoint pt = CGEventGetLocation(ev);
    CFRelease(ev);
    return pt.x >= left && pt.x < right && pt.y >= top && pt.y < bottom;
}

static bool ax_get_point(AXUIElementRef el, CFStringRef attr, CGPoint *out) {
    CFTypeRef val = NULL;
    if (AXUIElementCopyAttributeValue(el, attr, &val) != kAXErrorSuccess || !val) return false;
    bool ok = (CFGetTypeID(val) == AXValueGetTypeID()) &&
              AXValueGetValue((AXValueRef)val, kAXValueCGPointType, out);
    CFRelease(val);
    return ok;
}

static bool ax_get_size(AXUIElementRef el, CFStringRef attr, CGSize *out) {
    CFTypeRef val = NULL;
    if (AXUIElementCopyAttributeValue(el, attr, &val) != kAXErrorSuccess || !val) return false;
    bool ok = (CFGetTypeID(val) == AXValueGetTypeID()) &&
              AXValueGetValue((AXValueRef)val, kAXValueCGSizeType, out);
    CFRelease(val);
    return ok;
}

static NSString *ax_get_string(AXUIElementRef el, CFStringRef attr) {
    CFTypeRef val = NULL;
    if (AXUIElementCopyAttributeValue(el, attr, &val) != kAXErrorSuccess || !val) return nil;
    NSString *res = nil;
    if (CFGetTypeID(val) == CFStringGetTypeID()) {
        res = [(__bridge NSString *)val copy];
    }
    CFRelease(val);
    return res;
}

static NSString *ax_get_url_path(AXUIElementRef el) {
    CFTypeRef val = NULL;
    if (AXUIElementCopyAttributeValue(el, kAXURLAttribute, &val) != kAXErrorSuccess || !val) return nil;
    NSString *path = nil;
    if (CFGetTypeID(val) == CFURLGetTypeID()) {
        NSURL *url = (__bridge NSURL *)val;
        if (url.isFileURL) {
            path = [url.path copy];
        }
    }
    CFRelease(val);
    return path;
}

static pid_t pid_for_bundle(NSString *bundleId) {
    NSArray<NSRunningApplication *> *apps =
        [NSRunningApplication runningApplicationsWithBundleIdentifier:bundleId];
    return apps.count > 0 ? apps[0].processIdentifier : -1;
}

static int32_t finder_desktop_icon_size(void) {
    NSUserDefaults *finderDefaults = [[NSUserDefaults alloc] initWithSuiteName:@"com.apple.finder"];
    NSDictionary *desktop = [finderDefaults dictionaryForKey:@"DesktopViewSettings"];
    NSDictionary *iconView = desktop[@"IconViewSettings"];
    NSNumber *size = iconView[@"iconSize"];
    if (size && [size intValue] >= 16 && [size intValue] <= 128) {
        return [size intValue];
    }
    return 64;
}

static void collect_finder_items(
    AXUIElementRef container,
    int32_t default_icon_size,
    const ChRect *screens,
    int32_t screen_count,
    ChIconItem *out,
    int32_t max_count,
    int32_t *out_len,
    int depth
) {
    if (depth > 4 || *out_len >= max_count) return;
    CFTypeRef childrenRef = NULL;
    if (AXUIElementCopyAttributeValue(container, kAXChildrenAttribute, &childrenRef) != kAXErrorSuccess || !childrenRef) {
        return;
    }
    if (CFGetTypeID(childrenRef) != CFArrayGetTypeID()) {
        CFRelease(childrenRef);
        return;
    }
    NSArray *children = (__bridge NSArray *)childrenRef;
    for (id obj in children) {
        if (*out_len >= max_count) break;
        AXUIElementRef el = (__bridge AXUIElementRef)obj;
        NSString *role = ax_get_string(el, kAXRoleAttribute);
        if ([role isEqualToString:@"AXGroup"]) {
            // Check if this AXGroup represents an icon item (has URL/Filename/Title and reasonable size)
            NSString *path = ax_get_url_path(el);
            NSString *title = ax_get_string(el, kAXTitleAttribute);
            if (!path) {
                NSString *fname = ax_get_string(el, CFSTR("AXFilename"));
                if (fname.length > 0) {
                    path = [NSHomeDirectory() stringByAppendingPathComponent:
                            [@"Desktop" stringByAppendingPathComponent:fname]];
                } else if (title.length > 0) {
                    NSString *candidate = [NSHomeDirectory() stringByAppendingPathComponent:
                                           [@"Desktop" stringByAppendingPathComponent:title]];
                    if ([[NSFileManager defaultManager] fileExistsAtPath:candidate]) {
                        path = candidate;
                    }
                }
            }

            CGPoint pos = CGPointZero;
            CGSize sz = CGSizeZero;
            bool hasRect = ax_get_point(el, kAXPositionAttribute, &pos) &&
                           ax_get_size(el, kAXSizeAttribute, &sz);

            // A desktop container AXGroup spans the whole screen; an icon AXGroup is much smaller.
            bool is_item = hasRect && sz.width >= 20 && sz.height >= 20 &&
                           sz.width <= 320 && sz.height <= 320 &&
                           (path.length > 0 || title.length > 0);
            if (is_item) {
                // Try to locate a child AXImage for exact icon bounds (excluding text label).
                CGRect iconRect = CGRectZero;
                CFTypeRef subRef = NULL;
                if (AXUIElementCopyAttributeValue(el, kAXChildrenAttribute, &subRef) == kAXErrorSuccess && subRef) {
                    if (CFGetTypeID(subRef) == CFArrayGetTypeID()) {
                        for (id subObj in (__bridge NSArray *)subRef) {
                            AXUIElementRef sub = (__bridge AXUIElementRef)subObj;
                            NSString *subRole = ax_get_string(sub, kAXRoleAttribute);
                            if ([subRole isEqualToString:@"AXImage"]) {
                                CGPoint sp = CGPointZero;
                                CGSize ss = CGSizeZero;
                                if (ax_get_point(sub, kAXPositionAttribute, &sp) &&
                                    ax_get_size(sub, kAXSizeAttribute, &ss) &&
                                    ss.width >= 16 && ss.height >= 16) {
                                    iconRect = CGRectMake(sp.x, sp.y, ss.width, ss.height);
                                    break;
                                }
                            }
                        }
                    }
                    CFRelease(subRef);
                }

                int32_t side, ix, iy;
                if (iconRect.size.width >= 16) {
                    side = (int32_t)llround(fmin(iconRect.size.width, iconRect.size.height));
                    ix = (int32_t)llround(iconRect.origin.x + (iconRect.size.width - side) * 0.5);
                    iy = (int32_t)llround(iconRect.origin.y);
                } else {
                    side = default_icon_size;
                    if (side > (int32_t)sz.width) side = (int32_t)sz.width;
                    if (side > (int32_t)sz.height) side = (int32_t)sz.height;
                    ix = (int32_t)llround(pos.x + (sz.width - side) * 0.5);
                    iy = (int32_t)llround(pos.y);
                }

                if (side >= 16 && point_on_any_screen(ix + side / 2, iy + side / 2, screens, screen_count)) {
                    ChIconItem *dst = &out[*out_len];
                    dst->x = ix;
                    dst->y = iy;
                    dst->width = side;
                    dst->height = side;
                    dst->screen_top = screen_top_for_point(ix + side / 2, iy + side / 2, screens, screen_count);
                    dst->path[0] = '\0';
                    if (path.length > 0) {
                        strlcpy(dst->path, [path fileSystemRepresentation], sizeof(dst->path));
                    }
                    (*out_len)++;
                }
            } else {
                collect_finder_items(el, default_icon_size, screens, screen_count, out, max_count, out_len, depth + 1);
            }
        } else if ([role isEqualToString:@"AXScrollArea"]) {
            collect_finder_items(el, default_icon_size, screens, screen_count, out, max_count, out_len, depth + 1);
        }
    }
    CFRelease(childrenRef);
}

int32_t ch_scan_desktop_icons(ChIconItem *out, int32_t max_count, int32_t *out_status) {
    @autoreleasepool {
        if (!AXIsProcessTrusted()) {
            if (out_status) *out_status = 1;
            return 0;
        }
        pid_t pid = pid_for_bundle(@"com.apple.finder");
        if (pid <= 0) {
            if (out_status) *out_status = 2;
            return 0;
        }
        ChRect screens[32];
        int32_t screen_count = ch_get_screens(screens, 32);
        int32_t default_size = finder_desktop_icon_size();

        AXUIElementRef app = AXUIElementCreateApplication(pid);
        CFTypeRef childrenRef = NULL;
        AXError err = AXUIElementCopyAttributeValue(app, kAXChildrenAttribute, &childrenRef);
        int32_t found = 0;
        if (err == kAXErrorSuccess && childrenRef && CFGetTypeID(childrenRef) == CFArrayGetTypeID()) {
            NSArray *children = (__bridge NSArray *)childrenRef;
            for (id obj in children) {
                AXUIElementRef el = (__bridge AXUIElementRef)obj;
                NSString *role = ax_get_string(el, kAXRoleAttribute);
                // Finder's desktop is a top-level AXScrollArea (not a normal AXWindow).
                if ([role isEqualToString:@"AXScrollArea"]) {
                    collect_finder_items(el, default_size, screens, screen_count, out, max_count, &found, 0);
                } else if ([role isEqualToString:@"AXWindow"]) {
                    NSString *subrole = ax_get_string(el, kAXSubroleAttribute);
                    if ([subrole isEqualToString:@"AXDesktop"]) {
                        collect_finder_items(el, default_size, screens, screen_count, out, max_count, &found, 0);
                    }
                }
            }
            if (out_status) *out_status = 0;
        } else {
            if (out_status) *out_status = 2;
        }
        if (childrenRef) CFRelease(childrenRef);
        CFRelease(app);
        return found;
    }
}

int32_t ch_scan_dock_icons(
    ChIconItem *out,
    int32_t max_count,
    ChRect *out_dock_bar,
    bool *out_autohide,
    int32_t *out_status
) {
    @autoreleasepool {
        if (out_dock_bar) {
            memset(out_dock_bar, 0, sizeof(*out_dock_bar));
        }
        NSUserDefaults *dockDefaults = [[NSUserDefaults alloc] initWithSuiteName:@"com.apple.dock"];
        bool autohide = [dockDefaults boolForKey:@"autohide"];
        NSString *orientation = [dockDefaults stringForKey:@"orientation"] ?: @"bottom";
        if (out_autohide) *out_autohide = autohide;

        ChRect screens[32];
        int32_t screen_count = ch_get_screens(screens, 32);

        if (!AXIsProcessTrusted()) {
            // Even without Accessibility, infer bottom non-autohidden Dock bar from visibleFrame if possible.
            if (out_status) *out_status = 1;
            return 0;
        }

        pid_t pid = pid_for_bundle(@"com.apple.dock");
        if (pid <= 0) {
            if (out_status) *out_status = 2;
            return 0;
        }

        AXUIElementRef app = AXUIElementCreateApplication(pid);
        CFTypeRef childrenRef = NULL;
        AXError err = AXUIElementCopyAttributeValue(app, kAXChildrenAttribute, &childrenRef);
        int32_t found = 0;
        if (err == kAXErrorSuccess && childrenRef && CFGetTypeID(childrenRef) == CFArrayGetTypeID()) {
            NSArray *children = (__bridge NSArray *)childrenRef;
            for (id obj in children) {
                AXUIElementRef el = (__bridge AXUIElementRef)obj;
                NSString *role = ax_get_string(el, kAXRoleAttribute);
                if (![role isEqualToString:@"AXList"]) continue;

                CGPoint listPos = CGPointZero;
                CGSize listSz = CGSizeZero;
                bool hasList = ax_get_point(el, kAXPositionAttribute, &listPos) &&
                               ax_get_size(el, kAXSizeAttribute, &listSz);

                if (hasList && out_dock_bar && [orientation isEqualToString:@"bottom"] &&
                    listSz.width > listSz.height && listSz.width >= 80 && listSz.height >= 20) {
                    int32_t cx = (int32_t)llround(listPos.x + listSz.width * 0.5);
                    int32_t cy = (int32_t)llround(listPos.y + listSz.height * 0.5);
                    if (point_on_any_screen(cx, cy, screens, screen_count)) {
                        out_dock_bar->left = (int32_t)llround(listPos.x);
                        out_dock_bar->top = (int32_t)llround(listPos.y);
                        out_dock_bar->right = (int32_t)llround(listPos.x + listSz.width);
                        out_dock_bar->bottom = (int32_t)llround(listPos.y + listSz.height);
                        out_dock_bar->scale = 1.0f;
                    }
                }

                CFTypeRef itemsRef = NULL;
                if (AXUIElementCopyAttributeValue(el, kAXChildrenAttribute, &itemsRef) == kAXErrorSuccess &&
                    itemsRef && CFGetTypeID(itemsRef) == CFArrayGetTypeID()) {
                    NSArray *items = (__bridge NSArray *)itemsRef;
                    for (id itemObj in items) {
                        if (found >= max_count) break;
                        AXUIElementRef item = (__bridge AXUIElementRef)itemObj;
                        NSString *subrole = ax_get_string(item, kAXSubroleAttribute);
                        if ([subrole isEqualToString:@"AXSeparatorDockItem"] ||
                            [subrole isEqualToString:@"AXProcessSwitcherListDockItem"]) {
                            continue;
                        }
                        CGPoint pos = CGPointZero;
                        CGSize sz = CGSizeZero;
                        if (!ax_get_point(item, kAXPositionAttribute, &pos) ||
                            !ax_get_size(item, kAXSizeAttribute, &sz)) {
                            continue;
                        }
                        if (sz.width < 16 || sz.height < 16) continue;
                        int32_t ix = (int32_t)llround(pos.x);
                        int32_t iy = (int32_t)llround(pos.y);
                        int32_t iw = (int32_t)llround(sz.width);
                        int32_t ih = (int32_t)llround(sz.height);
                        int32_t cx = ix + iw / 2;
                        int32_t cy = iy + ih / 2;
                        if (!point_on_any_screen(cx, cy, screens, screen_count)) {
                            continue;
                        }
                        NSString *path = ax_get_url_path(item);
                        ChIconItem *dst = &out[found++];
                        dst->x = ix;
                        dst->y = iy;
                        dst->width = iw;
                        dst->height = ih;
                        dst->screen_top = screen_top_for_point(cx, cy, screens, screen_count);
                        dst->path[0] = '\0';
                        if (path.length > 0) {
                            strlcpy(dst->path, [path fileSystemRepresentation], sizeof(dst->path));
                        }
                    }
                }
                if (itemsRef) CFRelease(itemsRef);
                break;
            }
            if (out_status) *out_status = 0;
        } else {
            if (out_status) *out_status = 2;
        }
        if (childrenRef) CFRelease(childrenRef);
        CFRelease(app);
        return found;
    }
}

int32_t ch_scan_menubar_icons(ChIconItem *out, int32_t max_count) {
    @autoreleasepool {
        ChRect screens[32];
        int32_t screen_count = ch_get_screens(screens, 32);
        pid_t self_pid = getpid();
        CFArrayRef list = CGWindowListCopyWindowInfo(
            kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements,
            kCGNullWindowID
        );
        if (!list) return 0;
        int32_t found = 0;
        NSArray *windows = (__bridge NSArray *)list;
        for (NSDictionary *w in windows) {
            if (found >= max_count) break;
            NSNumber *layerNum = w[(__bridge NSString *)kCGWindowLayer];
            if (!layerNum || layerNum.intValue != 25) continue; // kCGStatusWindowLevel
            NSNumber *pidNum = w[(__bridge NSString *)kCGWindowOwnerPID];
            if (pidNum && pidNum.intValue == self_pid) continue;
            NSNumber *alphaNum = w[(__bridge NSString *)kCGWindowAlpha];
            if (alphaNum && alphaNum.doubleValue < 0.05) continue;

            NSDictionary *boundsDict = w[(__bridge NSString *)kCGWindowBounds];
            CGRect r = CGRectZero;
            if (!boundsDict || !CGRectMakeWithDictionaryRepresentation((__bridge CFDictionaryRef)boundsDict, &r)) {
                continue;
            }
            if (r.size.width < 12 || r.size.width > 220 || r.size.height < 14 || r.size.height > 44) {
                continue;
            }
            int32_t x = (int32_t)llround(r.origin.x);
            int32_t y = (int32_t)llround(r.origin.y);
            int32_t rw = (int32_t)llround(r.size.width);
            int32_t rh = (int32_t)llround(r.size.height);
            int32_t cx = x + rw / 2;
            int32_t cy = y + rh / 2;
            if (!point_on_any_screen(cx, cy, screens, screen_count)) {
                continue;
            }
            ChIconItem *dst = &out[found++];
            dst->x = x;
            dst->y = y;
            dst->width = rw;
            dst->height = rh;
            dst->screen_top = screen_top_for_point(cx, cy, screens, screen_count);
            dst->path[0] = '\0';
        }
        CFRelease(list);
        return found;
    }
}

bool ch_load_icon_32(const char *path, uint32_t *out_pixels) {
    if (!path || !path[0] || !out_pixels) return false;
    @autoreleasepool {
        NSString *nsPath = [[NSFileManager defaultManager] stringWithFileSystemRepresentation:path length:strlen(path)];
        if (nsPath.length == 0) return false;
        NSImage *img = [[NSWorkspace sharedWorkspace] iconForFile:nsPath];
        if (!img) return false;
        NSRect rect = NSMakeRect(0, 0, 32, 32);
        CGImageRef cgImg = [img CGImageForProposedRect:&rect context:nil hints:nil];
        if (!cgImg) return false;

        memset(out_pixels, 0, 32 * 32 * sizeof(uint32_t));
        CGColorSpaceRef cs = CGColorSpaceCreateDeviceRGB();
        CGContextRef ctx = CGBitmapContextCreate(
            out_pixels,
            32,
            32,
            8,
            32 * 4,
            cs,
            kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst
        );
        CGColorSpaceRelease(cs);
        if (!ctx) return false;
        CGContextSetInterpolationQuality(ctx, kCGInterpolationHigh);
        CGContextDrawImage(ctx, CGRectMake(0, 0, 32, 32), cgImg);
        CGContextRelease(ctx);
        return true;
    }
}

// ---------- Native Control Panel, Menu Bar Item & About Window ----------

@interface ChStyledButton : NSButton
@property (nonatomic, assign) NSInteger styleKind; // 0=primary crimson, 1=pill beige, 2=footer link, 3=bilibili purple, 4=amber ax pill
@property (nonatomic, assign) BOOL hovered;
@end

@implementation ChStyledButton
- (instancetype)initWithFrame:(NSRect)frame styleKind:(NSInteger)kind {
    self = [super initWithFrame:frame];
    if (!self) return nil;
    _styleKind = kind;
    self.bordered = NO;
    self.bezelStyle = NSBezelStyleShadowlessSquare;
    NSTrackingArea *area = [[NSTrackingArea alloc] initWithRect:NSZeroRect
                                                        options:NSTrackingMouseEnteredAndExited | NSTrackingActiveAlways | NSTrackingInVisibleRect
                                                          owner:self
                                                       userInfo:nil];
    [self addTrackingArea:area];
    return self;
}
- (void)mouseEntered:(NSEvent *)event { self.hovered = YES; [self setNeedsDisplay:YES]; }
- (void)mouseExited:(NSEvent *)event { self.hovered = NO; [self setNeedsDisplay:YES]; }

- (void)drawRect:(NSRect)dirtyRect {
    NSRect b = self.bounds;
    BOOL down = self.cell.isHighlighted;
    NSColor *bg = nil;
    NSColor *fg = nil;
    CGFloat radius = 8.0;
    NSFont *font = [NSFont systemFontOfSize:13.5 weight:NSFontWeightMedium];

    if (self.styleKind == 0) {
        // Primary Start/Pause crimson button (#bd3044)
        bg = down ? color_rgb(0x852233, 1.0) : (self.hovered ? color_rgb(0xa82838, 1.0) : color_rgb(0xbd3044, 1.0));
        fg = [NSColor whiteColor];
        radius = 8.0;
        font = [NSFont systemFontOfSize:15.0 weight:NSFontWeightSemibold];
    } else if (self.styleKind == 1) {
        // Language pill (#edf4fa -> warm #faf4ed in original BGR 0xfaf4ed = RGB 0xedf4fa; let's use warm festive cream #f6efe6 / #ebd9c4)
        bg = down ? color_rgb(0xb9d8f4, 1.0) : (self.hovered ? color_rgb(0xd5e7f9, 1.0) : color_rgb(0xedf4fa, 1.0));
        fg = color_rgb(0x265180, 1.0);
        radius = b.size.height * 0.5;
        font = [NSFont systemFontOfSize:12.5 weight:NSFontWeightMedium];
    } else if (self.styleKind == 2) {
        // Footer text link
        bg = self.hovered ? color_rgb(0xf2f5f8, 1.0) : [NSColor clearColor];
        fg = down ? color_rgb(0xbd3044, 1.0) : color_rgb(0x265180, 1.0);
        radius = 6.0;
        font = [NSFont systemFontOfSize:13.0 weight:NSFontWeightRegular];
    } else if (self.styleKind == 3) {
        // Bilibili pill (#ae3160 in BGR -> RGB #ffe7f3 / #ae3160)
        bg = down ? color_rgb(0xffb6dd, 1.0) : (self.hovered ? color_rgb(0xffd2eb, 1.0) : color_rgb(0xffe7f3, 1.0));
        fg = color_rgb(0xae3160, 1.0);
        radius = b.size.height * 0.5;
        font = [NSFont systemFontOfSize:13.0 weight:NSFontWeightMedium];
    } else {
        // Accessibility grant pill
        bg = down ? color_rgb(0xf4d299, 1.0) : (self.hovered ? color_rgb(0xfae2b8, 1.0) : color_rgb(0xfdf0d8, 1.0));
        fg = color_rgb(0x9a5400, 1.0);
        radius = b.size.height * 0.5;
        font = [NSFont systemFontOfSize:12.5 weight:NSFontWeightMedium];
    }

    if (bg && bg != [NSColor clearColor]) {
        NSBezierPath *path = [NSBezierPath bezierPathWithRoundedRect:b xRadius:radius yRadius:radius];
        [bg setFill];
        [path fill];
    }
    if (self.title.length > 0) {
        NSMutableParagraphStyle *ps = [[NSMutableParagraphStyle alloc] init];
        ps.alignment = NSTextAlignmentCenter;
        ps.lineBreakMode = NSLineBreakByTruncatingTail;
        NSDictionary *attrs = @{
            NSFontAttributeName: font,
            NSForegroundColorAttributeName: fg,
            NSParagraphStyleAttributeName: ps,
        };
        NSSize sz = [self.title sizeWithAttributes:attrs];
        NSRect textRect = NSMakeRect(b.origin.x + 4, b.origin.y + (b.size.height - sz.height) * 0.5 - 1.0, b.size.width - 8, sz.height + 2);
        [self.title drawInRect:textRect withAttributes:attrs];
    }
}
@end

@interface ChPanelView : NSView
@property (nonatomic, strong) NSImage *headerImage;
@property (nonatomic, copy) NSString *titleText;
@property (nonatomic, copy) NSString *subtitleText;
@property (nonatomic, copy) NSString *statusText;
@property (nonatomic, copy) NSString *areasText;
@property (nonatomic, copy) NSString *effectsText;
@property (nonatomic, copy) NSString *backgroundText;
@property (nonatomic, copy) NSString *hintText;
@property (nonatomic, copy) NSString *versionText;
@property (nonatomic, copy) NSString *axGrantedText;
@property (nonatomic, assign) BOOL axGranted;
@end

@implementation ChPanelView
- (BOOL)isFlipped { return YES; }

- (void)drawText:(NSString *)text inRect:(NSRect)r font:(NSFont *)font color:(NSColor *)color {
    if (!text.length) return;
    NSMutableParagraphStyle *ps = [[NSMutableParagraphStyle alloc] init];
    ps.alignment = NSTextAlignmentLeft;
    ps.lineBreakMode = NSLineBreakByTruncatingTail;
    NSDictionary *attrs = @{
        NSFontAttributeName: font,
        NSForegroundColorAttributeName: color,
        NSParagraphStyleAttributeName: ps,
    };
    NSSize sz = [text sizeWithAttributes:attrs];
    NSRect centered = NSMakeRect(r.origin.x, r.origin.y + (r.size.height - sz.height) * 0.5, r.size.width, sz.height + 2);
    [text drawInRect:centered withAttributes:attrs];
}

- (void)drawRect:(NSRect)dirtyRect {
    NSRect b = self.bounds;
    [[NSColor whiteColor] setFill];
    NSRectFill(b);

    if (self.headerImage) {
        [self.headerImage drawInRect:NSMakeRect(0, 0, b.size.width, 120)
                            fromRect:NSZeroRect
                           operation:NSCompositingOperationSourceOver
                            fraction:1.0
                      respectFlipped:YES
                               hints:nil];
    }

    NSColor *ink = color_rgb(0x223441, 1.0);
    NSColor *muted = color_rgb(0x546777, 1.0);
    NSColor *divider = color_rgb(0xe2e8ee, 1.0);

    [self drawText:self.titleText
            inRect:NSMakeRect(28, 21, 240, 42)
              font:[NSFont systemFontOfSize:28 weight:NSFontWeightBold]
             color:[NSColor whiteColor]];
    [self drawText:self.subtitleText
            inRect:NSMakeRect(30, 63, 220, 22)
              font:[NSFont systemFontOfSize:12.5 weight:NSFontWeightSemibold]
             color:color_rgb(0xffe3bd, 1.0)];

    [self drawText:self.statusText
            inRect:NSMakeRect(28, 121, 314, 34)
              font:[NSFont systemFontOfSize:12.5 weight:NSFontWeightRegular]
             color:muted];

    [divider setFill];
    NSRectFill(NSMakeRect(28, 156, 392, 1));
    NSRectFill(NSMakeRect(28, 330, 392, 1));
    NSRectFill(NSMakeRect(28, 398, 392, 1));
    NSRectFill(NSMakeRect(215, 176, 1, 139));

    [self drawText:self.areasText
            inRect:NSMakeRect(28, 166, 173, 30)
              font:[NSFont systemFontOfSize:16 weight:NSFontWeightBold]
             color:ink];
    [self drawText:self.effectsText
            inRect:NSMakeRect(244, 166, 178, 30)
              font:[NSFont systemFontOfSize:16 weight:NSFontWeightBold]
             color:ink];

    if (self.axGranted && self.axGrantedText.length > 0) {
        [self drawText:[NSString stringWithFormat:@"✓ %@", self.axGrantedText]
                inRect:NSMakeRect(28, 294, 178, 26)
                  font:[NSFont systemFontOfSize:12 weight:NSFontWeightMedium]
                 color:color_rgb(0x2a7a4b, 1.0)];
    }

    [self drawText:self.backgroundText
            inRect:NSMakeRect(28, 341, 242, 24)
              font:[NSFont systemFontOfSize:13.5 weight:NSFontWeightRegular]
             color:ink];
    [self drawText:self.hintText
            inRect:NSMakeRect(28, 365, 242, 22)
              font:[NSFont systemFontOfSize:12.5 weight:NSFontWeightRegular]
             color:muted];

    [self drawText:self.versionText
            inRect:NSMakeRect(28, 410, 120, 34)
              font:[NSFont systemFontOfSize:12 weight:NSFontWeightRegular]
             color:muted];
}
@end

@interface ChAppController : NSObject <NSApplicationDelegate, NSWindowDelegate>
@property (nonatomic, strong) NSWindow *panelWindow;
@property (nonatomic, strong) ChPanelView *panelView;
@property (nonatomic, strong) NSStatusItem *statusItem;
@property (nonatomic, strong) NSMenuItem *menuOpen;
@property (nonatomic, strong) NSMenuItem *menuToggle;
@property (nonatomic, strong) NSMenuItem *menuGrantAx;
@property (nonatomic, strong) NSMenuItem *menuQuit;
@property (nonatomic, strong) NSImage *appIcon;
@property (nonatomic, strong) NSMutableDictionary<NSNumber *, NSButton *> *controls;
@property (nonatomic, strong) ChStyledButton *startButton;
@property (nonatomic, strong) ChStyledButton *langButton;
@property (nonatomic, strong) ChStyledButton *githubButton;
@property (nonatomic, strong) ChStyledButton *aboutButton;
@property (nonatomic, strong) ChStyledButton *axButton;
@property (nonatomic, strong) NSWindow *aboutWindow;
@property (nonatomic, strong) NSTimer *timer;
@property (nonatomic, assign) BOOL fastTimer;
@property (nonatomic, assign) BOOL running;
@property (nonatomic, copy) NSString *startLabel;
@property (nonatomic, copy) NSString *pauseLabel;
@property (nonatomic, copy) NSString *biliUrl;
@end

@implementation ChAppController

- (void)applicationDidChangeScreenParameters:(NSNotification *)notification {
    refresh_cached_screens_on_main();
}

- (BOOL)windowShouldClose:(NSWindow *)sender {
    if (sender == self.panelWindow) {
        [self.panelWindow orderOut:nil];
        return NO;
    }
    return YES;
}

- (void)windowWillMiniaturize:(NSNotification *)notification {
    if (notification.object == self.panelWindow) {
        [self.panelWindow orderOut:nil];
    }
}

- (void)windowWillClose:(NSNotification *)notification {
    if (notification.object == self.aboutWindow) {
        self.aboutWindow = nil;
    }
}

- (void)onControlClicked:(NSButton *)sender {
    NSInteger tag = sender.tag;
    int32_t value = (sender.state == NSControlStateValueOn) ? 1 : 0;
    if (g_action_cb) {
        g_action_cb((int32_t)tag, value);
    }
}

- (void)onMenuOpen:(id)sender {
    [self showPanel];
}

- (void)onMenuToggle:(id)sender {
    if (g_action_cb) g_action_cb(1, 0);
}

- (void)onMenuGrantAx:(id)sender {
    if (g_action_cb) g_action_cb(12, 0);
}

- (void)onMenuQuit:(id)sender {
    if (g_action_cb) g_action_cb(1002, 0);
    [NSApp terminate:nil];
}

- (void)onBiliClicked:(id)sender {
    if (self.biliUrl.length > 0) {
        [[NSWorkspace sharedWorkspace] openURL:[NSURL URLWithString:self.biliUrl]];
    }
}

- (void)onAboutClose:(id)sender {
    [self.aboutWindow close];
    self.aboutWindow = nil;
}

- (void)showPanel {
    [NSApp activateIgnoringOtherApps:YES];
    [self.panelWindow makeKeyAndOrderFront:nil];
}

- (void)onTimer:(NSTimer *)timer {
    if (g_tick_cb) {
        g_tick_cb();
    }
}

- (void)setFastMode:(BOOL)fast {
    if (self.timer && self.fastTimer == fast) return;
    [self.timer invalidate];
    self.fastTimer = fast;
    NSTimeInterval interval = fast ? (1.0 / 60.0) : 0.10;
    self.timer = [NSTimer timerWithTimeInterval:interval
                                         target:self
                                       selector:@selector(onTimer:)
                                       userInfo:nil
                                        repeats:YES];
    [[NSRunLoop mainRunLoop] addTimer:self.timer forMode:NSRunLoopCommonModes];
}

- (NSButton *)makeCheckboxWithTag:(NSInteger)tag x:(CGFloat)x y:(CGFloat)y width:(CGFloat)w {
    NSButton *cb = [NSButton checkboxWithTitle:@"" target:self action:@selector(onControlClicked:)];
    cb.frame = NSMakeRect(x, y, w, 26);
    cb.tag = tag;
    cb.state = NSControlStateValueOn;
    cb.font = [NSFont systemFontOfSize:13.5 weight:NSFontWeightRegular];
    if (@available(macOS 10.14, *)) {
        cb.appearance = [NSAppearance appearanceNamed:NSAppearanceNameAqua];
    }
    self.controls[@(tag)] = cb;
    [self.panelView addSubview:cb];
    return cb;
}

- (void)setupWithPanelImage:(NSImage *)panelImg trayImage:(NSImage *)trayImg appIcon:(NSImage *)appIcon {
    self.appIcon = appIcon;
    self.controls = [NSMutableDictionary dictionary];

    // Control Panel Window (448 x 458)
    NSRect frame = NSMakeRect(0, 0, 448, 458);
    self.panelWindow = [[NSWindow alloc] initWithContentRect:frame
                                                   styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskMiniaturizable
                                                     backing:NSBackingStoreBuffered
                                                       defer:NO];
    self.panelWindow.releasedWhenClosed = NO;
    self.panelWindow.delegate = self;
    if (@available(macOS 10.14, *)) {
        self.panelWindow.appearance = [NSAppearance appearanceNamed:NSAppearanceNameAqua];
    }
    [self.panelWindow center];

    self.panelView = [[ChPanelView alloc] initWithFrame:frame];
    self.panelView.headerImage = panelImg;
    self.panelWindow.contentView = self.panelView;

    // Language switch button
    self.langButton = [[ChStyledButton alloc] initWithFrame:NSMakeRect(352, 125, 72, 26) styleKind:1];
    self.langButton.tag = 13;
    self.langButton.target = self;
    self.langButton.action = @selector(onControlClicked:);
    [self.panelView addSubview:self.langButton];

    // Left column checkboxes: Desktop(2), Dock(3), MenuBar(4)
    [self makeCheckboxWithTag:2 x:28 y:200 width:176];
    [self makeCheckboxWithTag:3 x:28 y:231 width:176];
    [self makeCheckboxWithTag:4 x:28 y:262 width:176];

    // Accessibility grant button under left column
    self.axButton = [[ChStyledButton alloc] initWithFrame:NSMakeRect(28, 294, 152, 26) styleKind:4];
    self.axButton.tag = 12;
    self.axButton.target = self;
    self.axButton.action = @selector(onControlClicked:);
    [self.panelView addSubview:self.axButton];

    // Right column checkboxes: Santa(6), Snow(5), Drift(7), Penguin(8)
    [self makeCheckboxWithTag:6 x:244 y:200 width:180];
    [self makeCheckboxWithTag:5 x:244 y:231 width:180];
    [self makeCheckboxWithTag:7 x:244 y:262 width:180];
    [self makeCheckboxWithTag:8 x:244 y:293 width:180];

    // Start / Pause button
    self.startButton = [[ChStyledButton alloc] initWithFrame:NSMakeRect(280, 345, 140, 42) styleKind:0];
    self.startButton.tag = 1;
    self.startButton.target = self;
    self.startButton.action = @selector(onControlClicked:);
    [self.panelView addSubview:self.startButton];

    // Footer buttons: GitHub(9), About(10)
    self.githubButton = [[ChStyledButton alloc] initWithFrame:NSMakeRect(230, 412, 94, 30) styleKind:2];
    self.githubButton.tag = 9;
    self.githubButton.target = self;
    self.githubButton.action = @selector(onControlClicked:);
    [self.panelView addSubview:self.githubButton];

    self.aboutButton = [[ChStyledButton alloc] initWithFrame:NSMakeRect(330, 412, 90, 30) styleKind:2];
    self.aboutButton.tag = 10;
    self.aboutButton.target = self;
    self.aboutButton.action = @selector(onControlClicked:);
    [self.panelView addSubview:self.aboutButton];

    // Menu Bar Status Item
    self.statusItem = [[NSStatusBar systemStatusBar] statusItemWithLength:NSSquareStatusItemLength];
    if (trayImg) {
        trayImg.size = NSMakeSize(18, 18);
        self.statusItem.button.image = trayImg;
    } else {
        self.statusItem.button.title = @"🎅";
    }
    NSMenu *menu = [[NSMenu alloc] init];
    self.menuOpen = [[NSMenuItem alloc] initWithTitle:@"Open panel" action:@selector(onMenuOpen:) keyEquivalent:@""];
    self.menuOpen.target = self;
    self.menuToggle = [[NSMenuItem alloc] initWithTitle:@"Pause" action:@selector(onMenuToggle:) keyEquivalent:@""];
    self.menuToggle.target = self;
    self.menuGrantAx = [[NSMenuItem alloc] initWithTitle:@"Grant Accessibility" action:@selector(onMenuGrantAx:) keyEquivalent:@""];
    self.menuGrantAx.target = self;
    self.menuQuit = [[NSMenuItem alloc] initWithTitle:@"Quit" action:@selector(onMenuQuit:) keyEquivalent:@"q"];
    self.menuQuit.target = self;

    [menu addItem:self.menuOpen];
    [menu addItem:self.menuToggle];
    [menu addItem:self.menuGrantAx];
    [menu addItem:[NSMenuItem separatorItem]];
    [menu addItem:self.menuQuit];
    self.statusItem.menu = menu;
}

@end

static ChAppController *g_controller = NULL;

static NSString *s_from_c(const char *s) {
    return s ? [NSString stringWithUTF8String:s] : @"";
}

void ch_app_init(
    const uint8_t *panel_png, size_t panel_len,
    const uint8_t *tray_png, size_t tray_len,
    const uint8_t *app_icon_png, size_t app_icon_len
) {
    @autoreleasepool {
        NSApplication *app = [NSApplication sharedApplication];
        [app setActivationPolicy:NSApplicationActivationPolicyAccessory];
        refresh_cached_screens_on_main();
        NSImage *panelImg = panel_png ? [[NSImage alloc] initWithData:[NSData dataWithBytes:panel_png length:panel_len]] : nil;
        NSImage *trayImg = tray_png ? [[NSImage alloc] initWithData:[NSData dataWithBytes:tray_png length:tray_len]] : nil;
        NSImage *appIcon = app_icon_png ? [[NSImage alloc] initWithData:[NSData dataWithBytes:app_icon_png length:app_icon_len]] : nil;
        if (appIcon) {
            [app setApplicationIconImage:appIcon];
        }
        g_controller = [[ChAppController alloc] init];
        app.delegate = g_controller;
        [g_controller setupWithPanelImage:panelImg trayImage:trayImg appIcon:appIcon];
    }
}

void ch_panel_set_strings(const ChPanelStrings *s) {
    if (!g_controller || !s) return;
    @autoreleasepool {
        g_controller.panelWindow.title = s_from_c(s->title);
        g_controller.panelView.titleText = s_from_c(s->title);
        g_controller.panelView.subtitleText = s_from_c(s->subtitle);
        g_controller.panelView.areasText = s_from_c(s->areas);
        g_controller.panelView.effectsText = s_from_c(s->effects);
        g_controller.panelView.backgroundText = s_from_c(s->background);
        g_controller.panelView.hintText = s_from_c(s->hint);
        g_controller.panelView.versionText = s_from_c(s->version);
        g_controller.panelView.axGrantedText = s_from_c(s->ax_granted);

        g_controller.langButton.title = s_from_c(s->switch_lang);
        g_controller.githubButton.title = s_from_c(s->github);
        g_controller.aboutButton.title = s_from_c(s->about);
        g_controller.axButton.title = s_from_c(s->grant_ax);

        g_controller.controls[@2].title = s_from_c(s->icons);
        g_controller.controls[@3].title = s_from_c(s->dock);
        g_controller.controls[@4].title = s_from_c(s->menubar);
        g_controller.controls[@6].title = s_from_c(s->santa);
        g_controller.controls[@5].title = s_from_c(s->snow);
        g_controller.controls[@7].title = s_from_c(s->drift);
        g_controller.controls[@8].title = s_from_c(s->penguin);

        g_controller.startLabel = s_from_c(s->start_label);
        g_controller.pauseLabel = s_from_c(s->pause_label);
        NSString *actionLabel = g_controller.running ? g_controller.pauseLabel : g_controller.startLabel;
        g_controller.startButton.title = actionLabel;

        g_controller.menuOpen.title = s_from_c(s->open_panel);
        g_controller.menuToggle.title = actionLabel;
        g_controller.menuGrantAx.title = s_from_c(s->grant_ax);
        g_controller.menuQuit.title = s_from_c(s->exit_app);
        g_controller.statusItem.button.toolTip = s_from_c(s->tray_tip);

        [g_controller.panelView setNeedsDisplay:YES];
        [g_controller.startButton setNeedsDisplay:YES];
        [g_controller.langButton setNeedsDisplay:YES];
        [g_controller.githubButton setNeedsDisplay:YES];
        [g_controller.aboutButton setNeedsDisplay:YES];
        [g_controller.axButton setNeedsDisplay:YES];
    }
}

void ch_panel_set_status(const char *status) {
    if (!g_controller) return;
    @autoreleasepool {
        g_controller.panelView.statusText = s_from_c(status);
        [g_controller.panelView setNeedsDisplay:YES];
    }
}

void ch_panel_set_running(bool running) {
    if (!g_controller) return;
    @autoreleasepool {
        g_controller.running = running;
        NSString *label = running ? g_controller.pauseLabel : g_controller.startLabel;
        if (label) {
            g_controller.startButton.title = label;
            g_controller.menuToggle.title = label;
            [g_controller.startButton setNeedsDisplay:YES];
        }
    }
}

void ch_panel_set_ax_granted(bool granted) {
    if (!g_controller) return;
    @autoreleasepool {
        g_controller.panelView.axGranted = granted;
        g_controller.axButton.hidden = granted;
        g_controller.menuGrantAx.hidden = granted;
        [g_controller.panelView setNeedsDisplay:YES];
    }
}

void ch_panel_show(void) {
    if (!g_controller) return;
    @autoreleasepool {
        [g_controller showPanel];
    }
}

void ch_set_fast_timer(bool fast) {
    if (!g_controller) return;
    @autoreleasepool {
        [g_controller setFastMode:fast];
    }
}

void ch_open_url(const char *url) {
    if (!url) return;
    @autoreleasepool {
        NSURL *u = [NSURL URLWithString:s_from_c(url)];
        if (u) [[NSWorkspace sharedWorkspace] openURL:u];
    }
}

void ch_show_about(
    const char *window_title,
    const char *app_title,
    const char *author_line,
    const char *port_line,
    const char *bili_label,
    const char *bili_url,
    const char *license_text,
    const char *close_label
) {
    if (!g_controller) return;
    @autoreleasepool {
        if (g_controller.aboutWindow) {
            [g_controller.aboutWindow makeKeyAndOrderFront:nil];
            return;
        }
        g_controller.biliUrl = s_from_c(bili_url);
        NSWindow *win = [[NSWindow alloc] initWithContentRect:NSMakeRect(0, 0, 440, 340)
                                                    styleMask:NSWindowStyleMaskTitled | NSWindowStyleMaskClosable
                                                      backing:NSBackingStoreBuffered
                                                        defer:NO];
        win.title = s_from_c(window_title);
        win.releasedWhenClosed = NO;
        win.delegate = g_controller;
        if (@available(macOS 10.14, *)) {
            win.appearance = [NSAppearance appearanceNamed:NSAppearanceNameAqua];
        }
        [win center];

        NSView *content = [[NSView alloc] initWithFrame:NSMakeRect(0, 0, 440, 340)];
        content.wantsLayer = YES;
        content.layer.backgroundColor = [[NSColor whiteColor] CGColor];
        win.contentView = content;

        NSImageView *iconView = [[NSImageView alloc] initWithFrame:NSMakeRect(20, 272, 44, 44)];
        iconView.image = g_controller.appIcon;
        [content addSubview:iconView];

        NSTextField *titleLbl = [NSTextField labelWithString:s_from_c(app_title)];
        titleLbl.frame = NSMakeRect(76, 296, 220, 22);
        titleLbl.font = [NSFont systemFontOfSize:16 weight:NSFontWeightBold];
        titleLbl.textColor = color_rgb(0x223441, 1.0);
        [content addSubview:titleLbl];

        NSTextField *authorLbl = [NSTextField labelWithString:s_from_c(author_line)];
        authorLbl.frame = NSMakeRect(76, 276, 220, 18);
        authorLbl.font = [NSFont systemFontOfSize:12.5 weight:NSFontWeightRegular];
        authorLbl.textColor = color_rgb(0x546777, 1.0);
        [content addSubview:authorLbl];

        NSTextField *portLbl = [NSTextField labelWithString:s_from_c(port_line)];
        portLbl.frame = NSMakeRect(76, 258, 340, 16);
        portLbl.font = [NSFont systemFontOfSize:11.5 weight:NSFontWeightRegular];
        portLbl.textColor = color_rgb(0x546777, 1.0);
        [content addSubview:portLbl];

        ChStyledButton *biliBtn = [[ChStyledButton alloc] initWithFrame:NSMakeRect(304, 282, 116, 30) styleKind:3];
        biliBtn.title = s_from_c(bili_label);
        biliBtn.target = g_controller;
        biliBtn.action = @selector(onBiliClicked:);
        [content addSubview:biliBtn];

        NSScrollView *scroll = [[NSScrollView alloc] initWithFrame:NSMakeRect(20, 56, 400, 190)];
        scroll.hasVerticalScroller = YES;
        scroll.borderType = NSBezelBorder;
        NSTextView *tv = [[NSTextView alloc] initWithFrame:NSMakeRect(0, 0, 384, 190)];
        tv.editable = NO;
        tv.selectable = YES;
        tv.font = [NSFont systemFontOfSize:12.0];
        tv.textColor = color_rgb(0x223441, 1.0);
        tv.textContainerInset = NSMakeSize(8, 8);
        tv.string = s_from_c(license_text);
        scroll.documentView = tv;
        [content addSubview:scroll];

        ChStyledButton *closeBtn = [[ChStyledButton alloc] initWithFrame:NSMakeRect(336, 14, 84, 30) styleKind:1];
        closeBtn.title = s_from_c(close_label);
        closeBtn.target = g_controller;
        closeBtn.action = @selector(onAboutClose:);
        [content addSubview:closeBtn];

        g_controller.aboutWindow = win;
        [NSApp activateIgnoringOtherApps:YES];
        [win makeKeyAndOrderFront:nil];
    }
}

void ch_app_run(ChActionCallback on_action, ChTickCallback on_tick) {
    @autoreleasepool {
        g_action_cb = on_action;
        g_tick_cb = on_tick;
        [g_controller setFastMode:YES];
        [NSApp run];
    }
}
