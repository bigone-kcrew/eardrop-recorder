import { invoke, isTauri } from "@tauri-apps/api/core";
import { ask, save } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useState } from "react";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";

type Entry = { path: string; id: string; mode: string; date: string; title: string; duration: number; bytes: number; state: string };
type Page = { recordings: Entry[]; next: string | null; usb_only?: boolean };
type Link = { kind: "usb"; port: string } | { kind: "wifi" };

export function DeviceFiles({ receivedIds }: { receivedIds: ReadonlySet<string> }) {
  const [ports, setPorts] = useState<string[]>([]);
  const [port, setPort] = useState("");
  const [kind, setKind] = useState<"usb" | "wifi">(navigator.userAgent.includes("Windows") ? "usb" : "wifi");
  const [usbOnly, setUsbOnly] = useState(false);
  const [entries, setEntries] = useState<Entry[]>([]);
  const [cursor, setCursor] = useState<string | null>(null);
  const [fetched, setFetched] = useState(false);
  const [copied, setCopied] = useState<ReadonlySet<string>>(new Set());
  const [busy, setBusy] = useState("");
  const [message, setMessage] = useState("");
  const [rename, setRename] = useState<{ path: string; title: string }>();
  const [filter, setFilter] = useState("all");
  const [showFormat, setShowFormat] = useState(false);

  const portsRefresh = useCallback(async () => {
    if (!isTauri() || !navigator.userAgent.includes("Windows")) return;
    try {
      const data = await invoke<{ ports: string[] }>("firmware_devices");
      setPorts(data.ports);
      setPort(current => data.ports.includes(current) ? current : data.ports.length === 1 ? data.ports[0] : "");
    } catch (error) { setMessage(String(error)); }
  }, []);
  useEffect(() => { void portsRefresh(); }, [portsRefresh]);
  useEffect(() => {
    setFetched(false);
    setUsbOnly(false);
    setEntries([]);
    setCursor(null);
    setMessage("");
    setShowFormat(false);
    setRename(undefined);
    setCopied(new Set());
  }, [kind, port]);

  const connection: Link = kind === "usb" ? { kind, port } : { kind };
  async function run(label: string, work: () => Promise<void>) {
    setBusy(label);
    setMessage(label);
    try { await work(); }
    catch (error) { setMessage(String(error)); }
    finally { setBusy(""); }
  }
  async function fetchPage(after = "") {
    const page = await invoke<Page>("device_catalog", { connection, after });
    setEntries(previous => after ? [...previous, ...page.recordings] : page.recordings);
    setCursor(page.next);
    setUsbOnly(kind === "usb" && page.usb_only === true);
    setFetched(true);
    setMessage("");
  }

  useEffect(() => {
    if (kind !== "usb" || !port) return;
    let current = true;
    setBusy("기기 목록을 읽는 중…");
    invoke<Page>("device_catalog", { connection: { kind: "usb", port }, after: "" })
      .then(page => {
        if (!current) return;
        setEntries(page.recordings);
        setCursor(page.next);
        setUsbOnly(page.usb_only === true);
        setFetched(true);
      })
      .catch(error => { if (current) setMessage(String(error)); })
      .finally(() => { if (current) setBusy(""); });
    return () => { current = false; };
  }, [kind, port]);

  const visible = entries.filter(entry => filter === "all" || entry.mode === filter);


  return <Card>
    <CardHeader>
      <CardTitle>녹음기 SD 카드</CardTitle>
      <CardDescription>녹음기에서 파일 목록을 읽고 필요한 WAV를 PC에 복사합니다.</CardDescription>
    </CardHeader>
    <CardContent className="flex flex-col gap-4">
      <div className="flex flex-wrap items-end gap-2">
        <label className="grid gap-1 text-sm">연결 방식
          <select value={kind} disabled={!!busy} onChange={event => setKind(event.target.value === "usb" ? "usb" : "wifi")}>
            {navigator.userAgent.includes("Windows") && <option value="usb">USB</option>}
            <option value="wifi">녹음기 Wi-Fi 직접 연결</option>
          </select>
        </label>
        {kind === "usb" && <>
          <label className="grid gap-1 text-sm">COM 포트
            <select value={port} disabled={!!busy} onChange={event => setPort(event.target.value)}>
              <option value="">{ports.length ? "포트 선택" : "감지된 포트 없음"}</option>
              {ports.map(value => <option key={value}>{value}</option>)}
            </select>
          </label>
          <Button variant="outline" disabled={!!busy} onClick={() => void portsRefresh()}>포트 새로고침</Button>
        </>}
        <Button disabled={!!busy || (kind === "usb" && !port)} onClick={() => void run("기기 목록을 읽는 중…", () => fetchPage())}>기기 목록 동기화</Button>
      </div>
      {kind === "wifi" && <p className="text-sm text-muted-foreground">USB를 분리하고 BOOT와 PWR을 함께 눌러 QR 설정을 연 뒤, PC를 화면에 표시된 EARDROP Wi-Fi에 연결하세요.</p>}
      {fetched && !entries.length && <p className="text-sm">SD 카드에 표시할 녹음이 없습니다.</p>}
      {!!entries.length && <label className="grid max-w-48 gap-1 text-sm">녹음 구분
        <select value={filter} onChange={event => setFilter(event.target.value)}>
          <option value="all">전체</option><option value="personal">음성 메모</option><option value="meeting">회의</option>
        </select>
      </label>}
      {!!entries.length && !visible.length && <p className="text-sm">이 페이지에 해당하는 녹음이 없습니다.</p>}
      {!!visible.length && <div className="overflow-x-auto"><table className="w-full text-left text-sm">
        <thead><tr><th>녹음</th><th>구분</th><th>상태</th><th><span className="sr-only">복사</span></th></tr></thead>
        <tbody>{visible.map(entry => <tr key={entry.path} className="border-t [&>td]:py-2 [&>td]:pr-3">
          <td>{entry.title || (entry.date ? entry.date.slice(0, 16).replace("T", " ") : entry.path.split("/").at(-1))}<br />
            <span className="text-xs text-muted-foreground">{Math.floor(entry.duration / 60)}분 {Math.floor(entry.duration % 60)}초 · {(entry.bytes / 1_000_000).toFixed(1)} MB</span></td>
          <td>{entry.mode === "meeting" ? "회의" : "음성 메모"}</td>
          <td><Badge variant="outline">{copied.has(entry.id) || receivedIds.has(entry.id) ? "PC에 있음" :
            entry.state === "sent" ? "이전 전송 완료" : entry.state === "conflict" ? "전송 충돌" : "기기에만 있음"}</Badge></td>
          <td><Button variant="outline" size="sm" disabled={!!busy} onClick={() => {
            void run("복사 위치를 선택하세요.", async () => {
              const destination = await save({ defaultPath: entry.path.split("/").at(-1) + ".wav", filters: [{ name: "WAV", extensions: ["wav"] }] });
              if (!destination) { setMessage(""); return; }
              setMessage("녹음을 PC로 복사하는 중…");
              await invoke("copy_device_recording", { connection, item: entry, destination });
              setCopied(previous => new Set([...previous, entry.id]));
              if (usbOnly) {
                try {
                  await invoke("manage_device_recording", { connection, item: entry, title: null, usbOnly: true });
                  setEntries(previous => previous.filter(row => row.path !== entry.path));
                  setMessage("WAV를 저장하고 SD 원본을 지웠습니다.");
                } catch (error) {
                  setMessage(`WAV는 저장했습니다. SD 원본을 지우지 못했습니다. ${String(error)}`);
                }
              } else {
                setMessage("WAV를 저장했습니다.");
              }
            });
          }}>WAV 복사</Button>
          {rename?.path === entry.path ? <form className="inline-flex flex-wrap gap-1" onSubmit={event => {
            event.preventDefault();
            const title = rename.title.trim();
            void run("녹음기 이름을 저장하는 중…", async () => {
              await invoke("manage_device_recording", { connection, item: entry, title });
              setEntries(previous => previous.map(row => row.path === entry.path ? { ...row, title } : row));
              setRename(undefined);
              setMessage("녹음기의 이름을 변경했습니다.");
            });
          }}>
            <input className="w-40 rounded-md border px-2" aria-label="기기 녹음 이름" value={rename.title}
              disabled={!!busy} maxLength={160} onChange={event => setRename({ path: entry.path, title: event.target.value })} />
            <Button type="submit" size="sm" disabled={!!busy}>저장</Button>
            <Button type="button" size="sm" variant="outline" disabled={!!busy} onClick={() => setRename(undefined)}>취소</Button>
          </form> : <Button variant="outline" size="sm" disabled={!!busy} onClick={() => setRename({ path: entry.path, title: entry.title })}>이름 변경</Button>}
          {(copied.has(entry.id) || receivedIds.has(entry.id)) && <Button variant="outline" size="sm" disabled={!!busy} onClick={() => {
            void run("삭제를 확인하는 중…", async () => {
              if (!await ask(`녹음기에서 ‘${entry.title || entry.date || entry.id}’ 원본을 삭제할까요? PC 복사본은 계속 사용할 수 있습니다.`, { title: "녹음기 원본 삭제", kind: "warning" })) { setMessage(""); return; }
              setMessage("녹음기 원본을 삭제하는 중…");
              await invoke("manage_device_recording", { connection, item: entry, title: null, usbOnly });
              setEntries(previous => previous.filter(row => row.path !== entry.path));
              setMessage("녹음기 원본을 삭제했습니다.");
            });
          }}>기기에서 삭제</Button>}</td>
        </tr>)}</tbody>
      </table></div>}
      {cursor && <Button variant="outline" className="self-start" disabled={!!busy} onClick={() => void run("다음 목록을 읽는 중…", () => fetchPage(cursor))}>더 보기</Button>}
      {kind === "usb" && <details open={showFormat} onToggle={event => setShowFormat(event.currentTarget.open)}>
        <summary className="cursor-pointer text-sm font-medium">SD 카드 포맷</summary>
        <p className="my-2 text-sm">FAT32로 포맷하면 카드의 녹음과 설정이 모두 지워집니다. 필요한 파일을 PC에 복사한 뒤 진행하세요.</p>
        <Button variant="destructive" disabled={!!busy || !port} onClick={() => {
          void run("포맷을 확인하는 중…", async () => {
            if (!await ask("SD 카드의 모든 녹음과 설정이 지워집니다. 포맷할까요?", { title: "SD 카드 포맷", kind: "warning" })) { setMessage(""); return; }
            setMessage("녹음기의 ‘SD FORMAT’ 화면에서 BOOT를 3초간 누른 뒤 놓으세요.");
            await invoke("format_device_sd", { port });
            setEntries([]);
            setCursor(null);
            setFetched(false);
            setShowFormat(false);
            setMessage("SD 카드 포맷이 완료됐습니다. 녹음기가 다시 시작합니다.");
          });
        }}>SD 카드 포맷 요청</Button>
      </details>}
      {message && <p role="status" className="text-sm">{message}</p>}
    </CardContent>
  </Card>;
}
