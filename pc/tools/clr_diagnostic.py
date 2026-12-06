"""0.2.2 독립 창의 첫 CLR 로드만 검사하는 Windows 진단 도구.

오류 메시지·파일 경로·환경 변수는 수집하거나 출력하지 않는다.
"""
import ctypes
import re
import sys


def describe_exception(exc):
    """예외 체인의 유형과 정수 오류 코드만 최대 8개까지 표시한다."""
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
        lines.append(name + (f' ({", ".join(codes)})' if codes else ''))
        todo.extend((current.__cause__, current.__context__))
    return ' → '.join(lines)


def check_clr():
    try:
        import clr  # noqa: F401 -- 실제 pywebview의 첫 import와 같은 검사
    except Exception as exc:
        return '첫 CLR 불러오기: 실패\n오류 유형: ' + describe_exception(exc)
    return '첫 CLR 불러오기: 성공'


def main():
    result = check_clr()
    if '--smoke' in sys.argv:
        return 0 if result.endswith('성공') else 1
    message = ('이어들어 0.2.2 독립 창 진단\n\n' + result +
               '\n\n이 결과 화면을 캡처해 전달해 주세요. 파일 경로나 오류 메시지는 표시하지 않습니다.')
    ctypes.windll.user32.MessageBoxW(None, message, '이어들어 진단', 0x40)
    return 0


if __name__ == '__main__':
    sys.exit(main())
