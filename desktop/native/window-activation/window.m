// Keeps a press on one of Hide's small windows from making Hide the active app, on macOS (`src/main/keepBehind.ts`).
//
// A Node-API module, so it loads in any Electron: `preventActivation(handle)` takes a window's native handle (its
// NSView, as `BrowserWindow.getNativeWindowHandle` gives it) and tells that view's window never to activate its app, as
// AppKit tells a non-activating NSPanel. Electron's `panel` window is no NSPanel, and macOS refuses it the
// non-activating style. It answers whether the window took it: false where the window or the method is missing.

#import <AppKit/AppKit.h>
#import <objc/message.h>
#include <node_api.h>

static napi_value PreventActivation(napi_env env, napi_callback_info info) {
  size_t argc = 1;
  napi_value argv[1];
  void *data = NULL;
  size_t length = 0;
  if (napi_get_cb_info(env, info, &argc, argv, NULL, NULL) != napi_ok || argc < 1 ||
      napi_get_buffer_info(env, argv[0], &data, &length) != napi_ok || length < sizeof(void *)) {
    napi_throw_type_error(env, NULL, "preventActivation takes a native window handle");
    return NULL;
  }
  NSView *view = (__bridge NSView *)(*(void **)data);
  NSWindow *window = [view isKindOfClass:[NSView class]] ? view.window : nil;
  SEL selector = NSSelectorFromString(@"_setPreventsActivation:");
  bool done = window != nil && [window respondsToSelector:selector];
  if (done) ((void (*)(id, SEL, BOOL))objc_msgSend)(window, selector, YES);
  napi_value result;
  napi_get_boolean(env, done, &result);
  return result;
}

NAPI_MODULE_INIT() {
  napi_value prevent;
  if (napi_create_function(env, "preventActivation", NAPI_AUTO_LENGTH, PreventActivation, NULL, &prevent) != napi_ok) return NULL;
  if (napi_set_named_property(env, exports, "preventActivation", prevent) != napi_ok) return NULL;
  return exports;
}
