#import <Foundation/Foundation.h>
#import <TargetConditionals.h>
#if TARGET_OS_OSX
#import <AppKit/AppKit.h>
#else
#import <UIKit/UIKit.h>
#endif

typedef struct {
    float safe[4], keyboard;
    bool contrast, reduced;
    uint8_t language[128];
} FjEnvironment;

void fj_environment(void *raw, FjEnvironment *out) {
    @autoreleasepool {
        [NSLocale.preferredLanguages.firstObject getCString:(char *)out->language
            maxLength:sizeof(out->language) encoding:NSUTF8StringEncoding];
#if TARGET_OS_OSX
        NSView *view = (__bridge NSView *)raw;
        NSWorkspace *workspace = NSWorkspace.sharedWorkspace;
        out->contrast = workspace.accessibilityDisplayShouldIncreaseContrast;
        out->reduced = workspace.accessibilityDisplayShouldReduceMotion;
        if (@available(macOS 11, *)) {
            NSEdgeInsets insets = view.safeAreaInsets;
            out->safe[0] = insets.left;
            out->safe[1] = insets.top;
            out->safe[2] = insets.right;
            out->safe[3] = insets.bottom;
        }
#else
        UIView *view = (__bridge UIView *)raw;
        out->contrast = UIAccessibilityDarkerSystemColorsEnabled();
        out->reduced = UIAccessibilityIsReduceMotionEnabled();
        UIEdgeInsets insets = view.safeAreaInsets;
        out->safe[0] = insets.left;
        out->safe[1] = insets.top;
        out->safe[2] = insets.right;
        out->safe[3] = insets.bottom;
        if (@available(iOS 15, *)) {
            // The guide also covers the bottom safe area with the keyboard down.
            CGRect keyboard = view.keyboardLayoutGuide.layoutFrame;
            if (!CGRectIsEmpty(keyboard) && CGRectIntersectsRect(keyboard, view.bounds)) {
                CGFloat height = CGRectGetMaxY(view.bounds) - CGRectGetMinY(keyboard);
                if (height > insets.bottom) out->keyboard = height;
            }
        }
#endif
    }
}

typedef void (*FjObserverCallback)(void *);
@interface FjEnvironmentObserver : NSObject {
@public
    void *context;
    FjObserverCallback changed, dispose;
}
@end

@implementation FjEnvironmentObserver
- (void)notify:(NSNotification *)notification {
    changed(context);
}

- (void)dealloc {
    [NSNotificationCenter.defaultCenter removeObserver:self];
#if TARGET_OS_OSX
    [NSWorkspace.sharedWorkspace.notificationCenter removeObserver:self];
#endif
    dispose(context);
}
@end

void *fj_watch_environment(void *owner, FjObserverCallback changed, FjObserverCallback dispose) {
    FjEnvironmentObserver *observer = [FjEnvironmentObserver new];
    observer->context = owner;
    observer->changed = changed;
    observer->dispose = dispose;
    NSNotificationCenter *center = NSNotificationCenter.defaultCenter;
    [center addObserver:observer selector:@selector(notify:)
        name:NSCurrentLocaleDidChangeNotification object:nil];
#if TARGET_OS_OSX
    [NSWorkspace.sharedWorkspace.notificationCenter addObserver:observer selector:@selector(notify:)
        name:NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification object:nil];
#else
    for (NSNotificationName notification in @[
        UIAccessibilityDarkerSystemColorsStatusDidChangeNotification,
        UIAccessibilityReduceMotionStatusDidChangeNotification,
        UIKeyboardDidChangeFrameNotification, UIKeyboardDidHideNotification,
        UIApplicationDidBecomeActiveNotification
    ]) {
        [center addObserver:observer selector:@selector(notify:) name:notification object:nil];
    }
#endif
    return (__bridge_retained void *)observer;
}

void fj_unwatch_environment(void *observer) {
    (void)CFBridgingRelease(observer);
}
