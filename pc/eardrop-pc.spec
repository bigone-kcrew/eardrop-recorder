# PyInstaller spec (one-folder). 사용: pyinstaller eardrop-pc.spec  (pc 폴더에서)
# 리눅스 개발 환경에서는 빌드하지 못했다. 윈도우에서 처음 빌드할 때 숨은 의존성 누락이 날 수 있다.
from PyInstaller.utils.hooks import collect_data_files, collect_submodules

datas = [
    ("eardrop_pc/ui/style.css", "eardrop_pc/ui"),
    ("eardrop_pc/ui/app.js", "eardrop_pc/ui"),
    ("eardrop_pc/ui/device.js", "eardrop_pc/ui"),
]
datas += collect_data_files("faster_whisper")  # VAD 등 패키지 안 데이터 파일
datas += collect_data_files("certifi")         # huggingface_hub(requests/httpx) 의 HTTPS 인증서 묶음

hiddenimports = []
for pkg in ("faster_whisper", "ctranslate2", "av", "huggingface_hub", "cryptography"):
    hiddenimports += collect_submodules(pkg)

a = Analysis(
    ["run_eardrop.py"],
    pathex=["."],
    datas=datas,
    hiddenimports=hiddenimports,
)
pyz = PYZ(a.pure)
exe = EXE(
    pyz,
    a.scripts,
    [],
    exclude_binaries=True,
    name="eardrop-pc",
    icon="assets/eardrop.ico",
    console=True,  # 사용자가 로그를 볼 수 있게 콘솔 창을 둔다
)
# 사용자용 안내 파일을 exe 옆(dist/eardrop-pc/)에 함께 둔다.
extra = [("읽어보세요.txt", "dist_files/읽어보세요.txt", "DATA"),
         ("사용설명서.html", "dist_files/사용설명서.html", "DATA")]
coll = COLLECT(exe, a.binaries, a.datas, extra, name="eardrop-pc")
