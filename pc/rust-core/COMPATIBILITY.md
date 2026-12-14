# Experimental receiver compatibility

The Rust fixture receiver is disabled for normal use and is not connected to a
device. When the bytes of a finished upload fail their SHA-256 check, it returns
422 and preserves those bytes under `.quarantine` before permitting a fresh
upload from offset zero. The legacy Python receiver deletes the bytes instead.

The fixture records recovery state before linking the bad file and resumes an
interrupted quarantine on the next start. If quarantine fails, it keeps the
partial and returns 503. There is no automatic deletion of quarantined data.
This is still an experiment: path races, directory sync and power-loss durability
are not solved. A real device and its response to 422/503 have not been tested;
do not enable real uploads based on these fixture results.

## Synthetic single-owner store

The experimental constructor `new_for_synthetic_store` accepts one existing
directory for disposable fixtures. A cooperative lock stays held from startup
recovery until the receiver closes. Recordings, tokens, the partial directory,
and the SQLite catalog all use paths within that directory.

When a verified upload finishes, its partial-state JSON also acts as the
publication journal. Before exposing either final file the receiver records
the exact metadata (including the assigned receive time), recording ID, size
and digest. It publishes metadata without replacing any file, hard-links the
verified WAV on the same volume, commits the SQLite registration, then removes
the partial and finally the journal. Reopening the store replays pending
intents. Conflicting content leaves the originals and intent available for
inspection. Recovery after process termination needs no request from the device.

Use a private local directory with hard links and one cooperating writer.
Windows reparse-point checks occur before opening files. They cannot prevent a
different process running under the same account from changing a path later.
An administrative process can also bypass the cooperative lock. The synthetic constructor
assumes a trusted directory. The paired CLI checks Windows DACLs as described below. The crash tests kill processes
at publication boundaries. Write caches and interrupted electricity require
separate filesystem and hardware verification. The normal receiver remains
disabled.

## Explicit LAN transport preview

The separate, default-off `experimental-lan-receiver` feature connects one TLS
listener to the journaled store. Its caller supplies an existing dedicated
directory, certificate/key, and a specific local IPv4 interface and port.
Loopback, RFC 1918, and link-local addresses are accepted. A wildcard or public
address, invalid TLS identity, missing or invalid token store, or an active
store owner fails startup. One request per TLS connection, four concurrent
connections, and a 30-second network deadline bound the listener. Radios, user
files and public interfaces are not needed for its loopback integration test.

## 기기별 페어링 및 수신

`experimental-lan-receiver` 기능으로 빌드한 `eardrop-receive`에서 명시적으로 시작한다.
아래의 PC 주소와 새 폴더는 시험 환경에 맞게 지정한다.

```powershell
eardrop-receive init C:\Users\Me\EardropPreview 192.168.1.20
eardrop-receive fingerprint C:\Users\Me\EardropPreview
eardrop-receive pair C:\Users\Me\EardropPreview C:\Users\Me\EardropPreview\pair-recorder1.json
eardrop-receive listen C:\Users\Me\EardropPreview 192.168.1.20:8766
```

최초 초기화에서 자체 서명 인증서를 만들고 leaf 인증서 DER의 SHA-256 지문을 표시한다.
이미 있는 폴더는 초기화를 거부한다. 전용 폴더의 개인 페어링 파일에는
해당 기기의 음성 메모 토큰, 회의 토큰과 지문이 들어 있다. 설정을 옮긴 뒤 이 파일은
삭제할 수 있다. 등록부에는 토큰 해시만 저장하고 콘솔에 토큰을 출력하지 않는다.
페어링 도중 실패하면 새 파일의 토큰이 등록되지 않았을 수 있으므로 새 이름으로
다시 발급한다. 수신 중에는 같은 저장소의 페어링이나 두 번째 실행이 차단된다.

페어링 방식에서는 같은 원본 녹음 ID라도 기기마다 별도 파일과 목록 항목에 저장한다.
토큰은 기기와 모드에 묶인다. 기기별 토큰 폐기 UI와 실제 녹음기 연결은 남아 있다. 기본 앱의 수신은 비활성 상태다.

### 페어링 파일을 Rust 펌웨어 설정에 옮기기

`pair-이름.json`은 토큰 전달용이다. Rust 펌웨어는 SD 루트의 `config.json`에서
서버별로 중첩된 `url`, `token`, `pin`을 읽는다. 기존 Wi-Fi와 녹음 설정을 유지하면서
다음 필드를 옮긴다.

| SD의 설정 필드 | 넣을 값 |
| --- | --- |
| `device_id` | 페어링 파일의 `device_id` |
| `personal.token` | `personal_token` |
| `meeting.token` | `meeting_token` |
| `personal.pin`, `meeting.pin` | 같은 PC의 `pin` |
| `personal.url`, `meeting.url` | `listen`이 표시한 기본 주소. 위 예에서는 `https://192.168.1.20:8766` |

펌웨어가 기본 주소에 `/ingest/personal` 또는 `/ingest/meeting`과 작업 경로를 붙인다.
페어링 파일을 그대로 `config.json`으로 복사하면 서버 주소와 모드별 토큰이 비게 된다.
두 파일 모두 토큰 원문을 담는다. 레포, 클라우드 동기화 폴더, 공개 로그에 넣지 않는다.

Windows에서 CLI의 `init`은 폴더를 생성하는 시점에 상속을 차단하고 현재 사용자,
SYSTEM, 로컬 관리자만 허용하는 DACL을 부여한다. 파일은 이 폴더의 권한을 상속한다.
기존 저장소를 열 때는 소유자와 하위 파일·폴더의 DACL을 검사한다. 다른 계정의
허용 규칙, 보호되지 않은 루트 DACL, 검사할 수 없는 규칙이나 재분석 지점이 있으면
페어링·수신을 시작하지 않는다. 기존 ACL을 자동 변경하지 않는다.

관리자와 같은 사용자로 실행되는 다른 프로그램은 이 경계의 안에 있다. 상위 경로의
이름 변경·교체 권한까지 통제하는 것은 아니므로 본인만 관리하는 로컬 상위 폴더를
사용한다. 예전 버전에서 노출됐을 수 있는 토큰은 ACL 검사로 폐기되지 않는다.
파일 삭제도 토큰을 폐기하지 않는다.
