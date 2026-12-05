"""Windows 실행 파일의 독립 창과 시작 오류 안내."""
import threading


def show_error(message):
    import ctypes
    ctypes.windll.user32.MessageBoxW(None, message, '이어들어 녹음기', 0x10)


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
