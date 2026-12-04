# 서버 수신 API 명세 (구현용)

서버 담당자가 그대로 구현할 수 있게 정리한 **통신 규격**이다. 보관·백업·STT 같은 처리 정책은 수신 서버마다 정한다. 동작 기준 구현은 `tools/mock_receiver/server.py`(실행 가능한 참고용)다. 이 문서의 응답 해석 규칙은 기기 코드(`core/upload_reply.cpp`)를 기준으로 썼다.

## 1. 주소와 인증
- 서버(개인 메모용, 회의용)마다 **기준 주소 하나**: 예 `https://<도메인>/recorder`. 기기는 이 뒤에 `/ingest/...`를 붙인다 → **기준 주소 끝에 `/`를 붙이지 않는다.**
- **HTTPS 필수**, 공인 CA 인증서(기기가 내장 CA 번들로 검증하며 끄는 옵션이 없다). 사설·만료 인증서는 연결 거부 → 기기는 보관 후 재시도만 한다.
  - **eardrop-pc(자체 서명 인증서) 주의:** 펌웨어 F2(설정의 `pin` = 서버 인증서 DER SHA-256 을 비교하는 지문 고정 TLS)가 구현될 때까지 기기는 eardrop-pc로 업로드할 수 없다. 지금 `pin`은 저장·형식 검사만 한다. 공인 CA 인증서를 쓰는 서버는 지금도 동작한다. eardrop-pc 수신 시험은 `tools/send_wav.py --pin <지문>`으로 한다(6절).
- **리다이렉트는 따라가지 않는다**(코드에 설정 없음). http→https, 도메인 변경, 슬래시 보정 리다이렉트가 없도록 최종 주소를 그대로 쓴다.
- 모든 요청: `Authorization: Bearer <토큰>`. 토큰은 서버별·용도별·기기별 **업로드 전용**(열람·삭제 불가). 토큰이 가리키는 용도(개인/회의)와 경로의 `{mode}`가 다르면 **403**, 토큰이 없거나 틀리면 **401**.

## 2. 엔드포인트 (`{mode}` = `personal` | `meeting`)

| 단계 | 요청 | 본문 | 성공 응답 |
|---|---|---|---|
| 시작·재개 | `POST /ingest/{mode}/start` | JSON 메타(3절) + `sha256`, `total_bytes` | `200 {"upload_id":"…","offset":N,"done":false}` |
| 조각 | `PUT /ingest/{mode}/{upload_id}?offset=N` | WAV 바이트(`application/octet-stream`), 조각 ≤ 4MB(최대 10MB 미만) | `200 {"received":M}` (지금까지 받은 총 바이트) |
| 완료 | `POST /ingest/{mode}/{upload_id}/finish` | `{"sha256":"<64자 16진수>"}` | `200 {"ok":true}` |

### 동작 규칙
- **start:** 같은 `recording_id`가 이미 있으면 새로 만들지 말고 진행 상태를 돌려준다(`offset`=이미 받은 바이트, 완료됐으면 `"done":true`). 같은 `recording_id`에 **다른 `sha256`이면 `409 {"error":"id_conflict"}`**.
- **PUT:** `offset`이 서버가 받은 바이트 수와 같을 때만 이어 붙인다. 이미 받은 구간이면 무시하고 `200 {"received":<받은 총량>}`. 어긋나면 `409 {"offset":<서버가 기대하는 위치>}` → 기기가 그 위치부터 다시 보낸다. 총 길이(`total_bytes`)를 넘으면 `400`.
- **finish:** 받은 총량이 `total_bytes`와 같고 **전체 SHA-256이 일치**하며 **영구 저장과 작업 등록을 마친 뒤에만** `{"ok":true}`(이것이 ACK, 기기는 이때 SD의 전송 완료로 표시). 총량이 모자라면 `409 {"offset":N}`. 해시 불일치는 `422`. 해시 불일치(422)가 난 미완료 업로드는 서버가 버리므로 다음 start는 offset 0부터 다시 받는다. 이미 완료된 건을 다시 받아도 같은 `200 {"ok":true}`(멱등).
- **만료·모름:** 모르는/만료된 `upload_id`는 `410` → 기기가 `start`부터 새로 시작한다(1회).
- **크기:** 본문 10MB 이상은 `413`(프록시 한도도 조각 크기보다 커야 한다).

## 3. start 본문(메타) 필드
`recording_id`(32자 16진수), `mode`, `device_id`, `start`(ISO8601 KST), `time_valid`(bool), `duration_s`, `sample_rate`, `agc{on,mean_gain}`, `mic_gain_db`, `markers`(초 배열, 원본 파일 기준), `dropped_bytes`, `recovered`(bool), `sha256`(전체 WAV, 소문자 16진수 64자), `fw_version`, `total_bytes`. 서버는 모르는 필드를 무시해야 한다. 이 메타는 음성 파일과 함께 영구 저장한다. `time_valid:false`면 서버 수신 시각을 함께 기록한다.
**검증(권장):** `recording_id`는 `[0-9A-Za-z_-]{1,64}`, `sha256`은 16진수 64자(대소문자 무시 비교)만 허용하고, 파일 이름·경로에 사용자 입력을 그대로 쓰지 않는다.

## 4. 기기가 응답을 해석하는 방식 (서버가 꼭 맞춰야 할 점)
- **HTTP 코드만 믿지 않는다.** 200이어도 본문이 약속한 JSON이 아니면 실패로 본다(프록시나 만료된 앱의 대체 HTML 페이지 방지). `start`는 `upload_id`(문자열), `PUT`은 `received`(숫자), `finish`는 `ok:true`가 있어야 한다.
- 응답 JSON은 **평평한 객체**로, 문자열 이스케이프는 `\" \\ \/ \n \r \t`만 쓴다(**`\uXXXX` 금지** — 기기가 해석하지 못한다).
- **재시도:** 네트워크 오류·5xx는 간격을 늘리며 최대 5회 재시도(start는 4회), 조각은 실패가 이어지면 256KB까지 줄여 다시 보낸다. 그 밖의 4xx는 재시도하지 않고 보관한다. 401/403은 "인증 실패"로 표시된다.
- `409`는 본문으로 구분한다: `{"offset":N}`은 위치 재동기화, `{"error":"id_conflict"}`은 충돌(녹음을 SD에 보관하고 "충돌"로 표시).
- 위치 재동기화가 한 업로드에서 8번을 넘거나 진전이 없는 `200`(received가 보낸 위치와 같음)은 포기한다.

## 5. 제한(제안값)
녹음당 최대 4시간·500MB, 기기당 동시 업로드 1개, 미완료 업로드 14일 보관. 이 값은 서버가 정한다(기기는 녹음 한 건을 최대 4시간으로 자른다).

## 6. 직접 시험하기 (기기 없이)
```
curl -sS -X POST https://<도메인>/recorder/ingest/personal/start \
  -H "Authorization: Bearer <토큰>" -H "Content-Type: application/json" \
  -d '{"recording_id":"00112233445566778899aabbccddeeff","sha256":"<64자>","total_bytes":320044}'
python3 tools/send_wav.py a.wav --url https://<도메인>/recorder --token <토큰> --mode personal
python3 tools/send_wav.py a.wav --url https://<PC IP>:8443 --token <토큰> --pin <64자 지문>   # eardrop-pc(자체 서명)
```
`send_wav.py`는 start → PUT → finish를 기기와 같은 순서로 수행하고 `finish 200 {'ok': True}`로 끝나면 통과다. 중간에 연결을 끊고 같은 파일을 다시 올려 이어올리기(offset)도 확인한다. `send_wav.py`의 recording_id는 기본으로 파일 SHA-256 앞 32자라서, 같은 파일로 다시 실행하면 끊긴 곳부터 이어 올리고(이미 끝났으면 완료만 확인한다), 새 녹음으로 올리려면 `--new-id`, 직접 정하려면 `--recording-id <ID>`를 쓴다. 토큰이 '-'로 시작하면 `--token=<토큰>`으로 쓴다.
**서버 통과 기준:** (1) 정상 업로드 후 저장된 WAV의 sha256 = 원본, (2) 같은 `recording_id` 재시도가 중복 저장되지 않음, (3) 다른 sha256이면 409, (4) 토큰 없음 401·용도 불일치 403, (5) 응답이 HTML 등으로 오염되지 않음.
