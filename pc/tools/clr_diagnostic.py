"""0.2.2 독립 창의 첫 CLR 로드만 검사하는 Windows 진단 도구.

오류 메시지·파일 경로·환경 변수 원문은 출력하거나 전송하지 않는다.
"""
import ctypes
import os
import re
import sys


_TRACE_FUNCTIONS = {
    'pythonnet': {'load', 'set_runtime_from_env', '_create_runtime_from_spec'},
    'clr_loader': {'get_netfx', 'get_coreclr'},
    'clr_loader.netfx': {'__init__', 'initialize', '_get_callable'},
    'clr_loader.ffi': {'load_netfx', 'load_hostfxr'},
    'clr_loader.hostfxr': {'__init__', '_get_callable'},
    'clr_loader.util.find': {'find_dotnet_root', 'find_runtimes'},
    'clr_loader.types': {'get_function', 'get_assembly'},
}

_ERROR_CATEGORIES = (
    ('Failed to resolve Python.Runtime.Loader.Initialize', 'managed_function'),
    ('Failed to initialize Python.Runtime.dll', 'python_runtime_initialize'),
    ('Failed to create a default .NET runtime', 'default_runtime_create'),
    ('Failed to create a .NET runtime (', 'configured_runtime_create'),
    ('Failed to find a suitable runtime', 'runtime_not_found'),
    ('Could not find a suitable hostfxr library', 'hostfxr_not_found'),
)


def _safe_details(exc):
    # Only known source identifiers and fixed labels are returned. Exception
    # text can contain a path or a secret, and is never displayed.
    locations = []
    tb = exc.__traceback__
    for _ in range(64):
        if tb is None:
            break
        module = tb.tb_frame.f_globals.get('__name__')
        function = tb.tb_frame.f_code.co_name
        if function in _TRACE_FUNCTIONS.get(module, ()):
            locations.append(f'{module}.{function}:{tb.tb_lineno}')
        tb = tb.tb_next
    try:
        message = str(exc)
    except Exception:
        message = ''
    categories = [label for prefix, label in _ERROR_CATEGORIES if message.startswith(prefix)]
    return ', '.join(categories + locations[-2:])


def describe_exception(exc):
    """예외 유형, 정수 코드, 허용된 실패 위치만 최대 8개까지 표시한다."""
    todo, seen, lines = [exc], set(), []
    while todo and len(seen) < 8:
        current = todo.pop(0)
        if current is None or id(current) in seen:
            continue
        seen.add(id(current))
        name = type(current).__name__
        if not re.fullmatch(r'[A-Za-z][A-Za-z0-9_]{0,79}', name):
            name = 'Exception'
        codes = []
        for key in ('winerror', 'errno', 'hresult', 'HResult'):
            try:
                value = getattr(current, key, None)
            except Exception:
                continue
            if type(value) is int and -(2**31) <= value < 2**32:
                codes.append(f'{key}={value}')
        details = _safe_details(current)
        if details:
            codes.append(details)
        lines.append(name + (f' ({", ".join(codes)})' if codes else ''))
        todo.extend((current.__cause__, current.__context__))
    return ' → '.join(lines)


def check_clr():
    try:
        import clr  # noqa: F401 -- 실제 pywebview의 첫 import와 같은 검사
    except Exception as exc:
        return '첫 CLR 불러오기: 실패\n오류 유형: ' + describe_exception(exc)
    return '첫 CLR 불러오기: 성공'


def runtime_configuration():
    selected = os.environ.get('PYTHONNET_RUNTIME', 'default')
    if selected not in ('default', 'netfx', 'coreclr', 'mono'):
        selected = '기타'
    configured = any(k.upper().startswith(('PYTHONNET_NETFX_', 'PYTHONNET_CORECLR_',
                                            'PYTHONNET_MONO_')) for k in os.environ)
    return f'런타임 선택: {selected}\n추가 런타임 설정: {"설정됨" if configured else "없음"}'


def main():
    result = check_clr()
    if '--smoke' in sys.argv:
        return 0 if result.endswith('성공') else 1
    message = ('이어들어 0.2.2 독립 창 진단\n\n' + runtime_configuration() + '\n' + result +
               '\n\n이 결과 화면을 캡처해 전달해 주세요. 파일 경로나 오류 원문은 표시하지 않습니다.')
    ctypes.windll.user32.MessageBoxW(None, message, '이어들어 진단', 0x40)
    return 0


if __name__ == '__main__':
    sys.exit(main())
