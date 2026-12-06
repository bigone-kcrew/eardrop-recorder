"""Windows 실행 파일의 독립 창과 시작 오류 안내."""
import threading


def show_error(message):
    import ctypes
    ctypes.windll.user32.MessageBoxW(None, message, '이어들어 녹음기', 0x10)


def webview2_runtime():
    """Check the documented per-machine and per-user runtime registry keys."""
    try:
        import winreg
        key = r"Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}"
        for hive, flags in ((winreg.HKEY_LOCAL_MACHINE, winreg.KEY_READ | winreg.KEY_WOW64_32KEY),
                            (winreg.HKEY_CURRENT_USER, winreg.KEY_READ)):
            try:
                with winreg.OpenKey(hive, key, 0, flags) as entry:
                    version, _ = winreg.QueryValueEx(entry, 'pv')
                if version and str(version) != '0.0.0.0':
                    return '확인됨'
            except OSError:
                continue
        return '확인되지 않음'
    except (ImportError, OSError, AttributeError):
        return '확인할 수 없음'


def diagnostic(exc):
    # Exception text may contain local paths or credentials; never show it.
    names = []
    seen = set()
    while exc is not None and id(exc) not in seen and len(names) < 5:
        seen.add(id(exc))
        names.append(type(exc).__name__)
        exc = exc.__cause__ or (None if exc.__suppress_context__ else exc.__context__)
    return f'오류 유형: {" → ".join(names)}\nWebView2 런타임: {webview2_runtime()}'


def ask_browser_fallback(details):
    import ctypes
    message = ('독립 창을 열지 못했습니다.\n' + details +
               '\n\n기본 브라우저에서 이어서 사용하시겠습니까?'
               '\n브라우저로 실행하면 별도 종료 창에서 프로그램을 종료할 수 있습니다.')
    return ctypes.windll.user32.MessageBoxW(None, message, '이어들어 녹음기', 0x24) == 6


def wait_for_browser_shutdown(url):
    import ctypes
    message = ('브라우저에서 이어들어가 열려 있습니다.\n' + url +
               '\n\n이 창을 열어 둔 동안 녹음을 받을 수 있습니다.'
               '\n프로그램을 끝내려면 확인을 누르세요. 그러면 녹음 수신도 중지됩니다.'
               '\n브라우저 탭만 닫아서는 프로그램이 종료되지 않습니다.')
    ctypes.windll.user32.MessageBoxW(None, message, '이어들어 종료', 0x40)


def run_window(url, smoke=False):
    import webview
    webview.settings['ALLOW_DOWNLOADS'] = True
    window = webview.create_window('이어들어 녹음기', url, width=1100, height=760,
                                   min_size=(640, 480))
    if not smoke:
        webview.start(gui='edgechromium')
        return

    loaded = threading.Event()
    window.events.loaded += lambda: loaded.set()

    def close_after_load():
        loaded.wait(30)
        window.destroy()

    webview.start(close_after_load, gui='edgechromium')
    if not loaded.is_set():
        raise RuntimeError('독립 창의 화면을 불러오지 못했습니다')
