# PyInstaller spec (one-folder). 사용: pyinstaller eardrop-pc.spec  (pc 폴더에서)
# Windows에서는 pywebview의 PyInstaller 훅으로 WebView2 의존성을 수집한다.
from PyInstaller.utils.hooks import collect_data_files, collect_submodules

datas = [
    ("eardrop_pc/ui/style.css", "eardrop_pc/ui"),
    ("eardrop_pc/ui/app.js", "eardrop_pc/ui"),
    ("eardrop_pc/ui/device.js", "eardrop_pc/ui"),
    # pywebview 6.2.1 wheel excludes this upstream WebView2 redistribution notice.
    ("third_party/Microsoft.Web.WebView2.LICENSE.md", "webview/lib"),
]
datas += collect_data_files("faster_whisper")  # VAD 등 패키지 안 데이터 파일
datas += collect_data_files("certifi")         # huggingface_hub(requests/httpx) 의 HTTPS 인증서 묶음

hiddenimports = ["webview"]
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
    console=False,  # 독립 프로그램 창만 표시
)
# 사용자용 안내 파일을 exe 옆(dist/eardrop-pc/)에 함께 둔다.
extra = [("읽어보세요.txt", "dist_files/읽어보세요.txt", "DATA"),
         ("사용설명서.html", "dist_files/사용설명서.html", "DATA")]
coll = COLLECT(exe, a.binaries, a.datas, extra, name="eardrop-pc")
