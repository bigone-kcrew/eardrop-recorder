"""회의록 CSV(엑셀용). 발언 한 줄에 한 행. BOM 은 파일로 쓸 때(pipeline) 붙인다."""
import csv
import io
from datetime import timedelta

from ..edits import TRIM_CHARS
from .model import Minutes, speaker_label
from .render_md import _parse_start, fmt_time, marked_indices

HEADER = ["날짜", "시작시각(경과)", "절대시각", "화자", "내용", "마커"]
_FORMULA_START = ("=", "+", "-", "@", "\t", "\r")


def _cell(v) -> str:
    """CSV/수식 주입 방지: 수식으로 읽힐 수 있는 첫 글자 앞에 작은따옴표를 붙인다.
    앞 공백(전각 공백 U+3000·BOM U+FEFF 포함)을 지우고 읽는 프로그램도 있으므로 지운 값으로도 확인한다."""
    s = str(v)
    guard = s.startswith(_FORMULA_START) or s.lstrip(TRIM_CHARS).startswith(_FORMULA_START)
    return "'" + s if guard else s


def render(m: Minutes) -> str:
    """m.utterances 는 수정(화자 옮기기)이 적용된 최종 발언, m.speaker_names 는 최종 이름."""
    t0 = _parse_start(m.start_iso)
    starred = marked_indices(m.utterances, m.markers)
    buf = io.StringIO()
    w = csv.writer(buf, dialect="excel")
    w.writerow(HEADER)
    for i, u in enumerate(m.utterances):
        if t0 is None:  # 시작 시각을 모르면 날짜 칸에 받은 문자열, 절대시각은 비움
            day, clock = str(m.start_iso or ""), ""
        else:
            t = t0 + timedelta(seconds=max(0, int(u.start)))
            day, clock = f"{t:%Y-%m-%d}", f"{t:%H:%M:%S}"
        w.writerow([_cell(x) for x in (day, fmt_time(u.start), clock, speaker_label(m, u.speaker),
                                       u.text, "★" if i in starred else "")])
    return buf.getvalue()
