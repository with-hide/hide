// Keeps one of Hide's small windows apart from Hide the app, on macOS (`src/main/keepBehind.ts`): a press on it never
// makes Hide the active app, and hiding Hide (⌘H) leaves it where it stands.
//
// A Node-API module, so it loads in any Electron: `standApart(handle)` takes a window's native handle (its NSView, as
// `BrowserWindow.getNativeWindowHandle` gives it) and tells that view's window never to activate its app, as AppKit
// tells a non-activating NSPanel (Electron's `panel` window is no NSPanel, and macOS refuses it the non-activating
// style), and never to hide with it (`canHide`). It answers whether the window took both: false where the window or the
// method is missing.

#import <AppKit/AppKit.h>
#import <objc/message.h>
#include <node_api.h>

static napi_value StandApart(napi_env env, napi_callback_info info) {
  size_t argc = 1;
  napi_value argv[1];
  void *data = NULL;
  size_t length = 0;
  if (napi_get_cb_info(env, info, &argc, argv, NULL, NULL) != napi_ok || argc < 1 ||
      napi_get_buffer_info(env, argv[0], &data, &length) != napi_ok || length < sizeof(void *)) {
    napi_throw_type_error(env, NULL, "standApart takes a native window handle");
    return NULL;
  }
  NSView *view = (__bridge NSView *)(*(void **)data);
  NSWindow *window = [view isKindOfClass:[NSView class]] ? view.window : nil;
  SEL selector = NSSelectorFromString(@"_setPreventsActivation:");
  bool done = window != nil && [window respondsToSelector:selector];
  if (done) {
    ((void (*)(id, SEL, BOOL))objc_msgSend)(window, selector, YES);
    window.canHide = NO;
  }
  napi_value result;
  napi_get_boolean(env, done, &result);
  return result;
}

NAPI_MODULE_INIT() {
  napi_value apart;
  if (napi_create_function(env, "standApart", NAPI_AUTO_LENGTH, StandApart, NULL, &apart) != napi_ok) return NULL;
  if (napi_set_named_property(env, exports, "standApart", apart) != napi_ok) return NULL;
  return exports;
}
