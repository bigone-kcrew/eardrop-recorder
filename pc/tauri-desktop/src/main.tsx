import { invoke, isTauri } from "@tauri-apps/api/core";
import { open, save } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Firmware } from "./firmware";
import { fileIn, FolderSettings, type Folders } from "./folders";
import "./index.css";

type Recording = { date: string; mode: string; duration: number; status: string };
type Snapshot = { stage: string; download: string; error?: string };
type Result = { title: string; utterances: { start: number; speaker: number | null; text: string }[] };
const initial: Snapshot = { stage: "idle", download: "idle" };
const models = {
  "whisper-tiny": "Whisper tiny", "whisper-small": "Whisper small Q5",
  "whisper-medium": "Whisper medium Q5", "whisper-large-v3-turbo": "Whisper large-v3-turbo Q5",
  "whisper-large-v3": "Whisper large-v3 Q5", "cohere-nano": "Cohere Transcribe 2 Nano",
  "cohere-2": "Cohere Transcribe 2",
};
type ModelId = keyof typeof models;
const labels: Record<string, string> = {
  idle: "대기 중", queued: "대기 중", transcribing: "전사 중", diarizing: "화자 구분 중",
  rendering: "결과 작성 중", completed: "완료", cancelled: "취소됨", failed: "실패",
  running: "다운로드 중", cancelling: "취소 중", received: "수신됨", done: "완료"
};
const time = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

function App() {
  const [tab, setTab] = useState("inbox");
  const [folders, setFolders] = useState<Folders>();
  const [inbox, setInbox] = useState<string>();
  const [rows, setRows] = useState<Recording[]>([]);
  const [model, setModel] = useState<ModelId>("whisper-tiny");
  const [mode, setMode] = useState("memo");
  const [diarization, setDiarization] = useState("none");
  const [sttDevice, setSttDevice] = useState("cpu");
  const [diarDevice, setDiarDevice] = useState("cpu");
  const [worker, setWorker] = useState<Snapshot>(initial);
  const [result, setResult] = useState<Result>();
  const [format, setFormat] = useState("html");
  const [notice, setNotice] = useState("");
  const [starting, setStarting] = useState(false);
  const active = starting || ["queued", "transcribing", "diarizing", "rendering"].includes(worker.stage);
  const downloading = ["running", "cancelling"].includes(worker.download);

  async function action(callback: () => Promise<void>) {
    setNotice("");
    try {
      if (!isTauri()) throw new Error("이어들어 데스크톱 앱에서 사용할 수 있습니다.");
      await callback();
    } catch (error) { setNotice(String(error).replace(/^Error: /, "")); }
  }

  useEffect(() => {
    if (!isTauri()) return;
    invoke<Folders>("folders").then(setFolders).catch((error) => setNotice(String(error)));
  }, []);

  useEffect(() => {
    if (!isTauri()) return;
    let current = true;
    let polling = false;
    async function poll() {
      if (polling) return;
      polling = true;
      try {
        const next = await invoke<Snapshot>("status");
        if (current) setWorker(next);
      } catch (error) { if (current) setNotice(String(error)); }
      finally { polling = false; }
    }
    void poll();
    void invoke<boolean>("window_smoke_enabled").then(async (enabled) => {
      if (!enabled) return;
      const snapshot = await invoke<Snapshot>("status");
      if (snapshot.stage === "idle" && document.querySelector("h1")?.textContent === "받은 녹음") {
        const usb = await invoke<{ state: string }>("firmware_progress");
        const devices = await invoke<{ ports: string[] }>("firmware_devices");
        if (usb.state === "" && Array.isArray(devices.ports)) await invoke("finish_window_smoke");
      }
    }).catch((error) => { if (current) setNotice(String(error)); });
    const timer = setInterval(() => void poll(), 350);
    return () => { current = false; clearInterval(timer); };
  }, []);

  useEffect(() => {
    if (worker.stage !== "completed") return;
    let current = true;
    invoke<Result>("transcript").then((value) => {
      if (current) { setResult(value); setTab("results"); }
    }).catch((error) => { if (current) setNotice(String(error)); });
    return () => { current = false; };
  }, [worker.stage]);

  useEffect(() => {
    if (!folders || !isTauri()) return;
    let current = true;
    invoke<Recording[]>("open_saved_inbox").then((data) => {
      if (current && data) {
        setInbox(folders.recordings);
        setRows(data);
      }
    }).catch((error) => { if (current) setNotice(String(error)); });
    return () => { current = false; };
  }, [folders]);

  const chooseInbox = () => action(async () => {
    const folder = await open({ title: "녹음 수신 폴더 선택", directory: true, defaultPath: inbox || folders?.recordings });
    if (typeof folder !== "string") return;
    const data = await invoke<Recording[]>("open_inbox", { folder });
    setInbox(folder);
    setRows(data);
  });

  const start = (receivedIndex?: number) => action(async () => {
    const audio = receivedIndex === undefined
      ? await open({ title: "전사할 녹음 선택", filters: [{ name: "음성 파일", extensions: ["wav", "m4a"] }] })
      : undefined;
    if (receivedIndex === undefined && typeof audio !== "string") return;
    setStarting(true);
    try {
      await invoke("start_job", { job: { audio, receivedIndex, model, mode, diarization, sttDevice, diarDevice } });
      setResult(undefined);
      setWorker((before) => ({ ...before, stage: "queued", error: undefined }));
    } finally { setStarting(false); }
  });

  const saveResult = () => action(async () => {
    const path = await save({ defaultPath: folders ? fileIn(folders.output, `이어들어.${format}`) : `이어들어.${format}`, filters: [{ name: format.toUpperCase(), extensions: [format] }] });
    if (!path) return;
    await invoke("save_result", { path });
    setNotice("결과를 저장했습니다.");
  });

  return <Tabs value={tab} onValueChange={setTab}>
    <header className="border-b bg-card">
      <div className="mx-auto flex max-w-6xl flex-wrap items-center gap-x-6 gap-y-2 px-5 py-3">
        <span className="font-bold">이어들어 녹음기</span>
        <TabsList className="h-auto flex-wrap bg-transparent">
          <TabsTrigger value="inbox">받은 녹음</TabsTrigger>
          <TabsTrigger value="results">결과</TabsTrigger>
          <TabsTrigger value="device">기기 연결</TabsTrigger>
          <TabsTrigger value="settings">설정</TabsTrigger>
        </TabsList>
      </div>
    </header>
    <main className="mx-auto w-full max-w-6xl space-y-4 px-5 py-6">
      <div role="status" aria-live="polite">{notice || worker.error ? <p className="rounded-lg border bg-card p-3 text-sm">{notice || worker.error}</p> : null}</div>
      <TabsContent value="inbox" className="space-y-4">
        <h1 className="text-xl font-bold">받은 녹음</h1>
        <div className="grid gap-4 md:grid-cols-[2fr_1fr]">
          <Card>
            <CardHeader><CardTitle>녹음 처리</CardTitle><CardDescription>WAV·M4A 파일을 열거나 받은 녹음에서 선택합니다.</CardDescription></CardHeader>
            <CardContent className="space-y-4">
              <label className="grid max-w-xs gap-1 text-sm">파일 문서 형식<select value={mode} onChange={(e) => setMode(e.target.value)}><option value="memo">음성 메모</option><option value="lecture">강연</option><option value="meeting">회의</option></select></label>
              <div className="flex flex-wrap gap-2">
              <Button onClick={() => void start()} disabled={active || downloading}>파일 전사</Button>
              <Button variant="outline" onClick={() => void chooseInbox()}>수신 폴더 열기</Button>
              <Button variant="outline" onClick={() => void action(() => invoke("cancel", { download: false }))} disabled={!active}>취소</Button>
              </div>
            </CardContent>
          </Card>
          <Card>
            <CardHeader><CardTitle>처리 상태</CardTitle><CardDescription aria-live="polite">{labels[worker.stage]}</CardDescription></CardHeader>
            <CardContent><Badge variant="secondary">{models[model]}</Badge></CardContent>
          </Card>
        </div>
        <Card>
          <CardHeader><CardTitle>수신 목록</CardTitle><CardDescription>{inbox ? `${rows.length}건` : "수신 폴더를 열면 녹음이 표시됩니다."}</CardDescription></CardHeader>
          {rows.length > 0 && <CardContent className="overflow-x-auto"><table className="w-full text-left text-sm">
            <thead className="text-muted-foreground"><tr><th scope="col">시작</th><th scope="col">구분</th><th scope="col">길이</th><th scope="col">상태</th><th scope="col"><span className="sr-only">작업</span></th></tr></thead>
            <tbody>{rows.map((row, i) => <tr key={i} className="border-t [&>td]:py-2 [&>td]:pr-3">
              <td>{row.date.replace("T", " ")}</td><td>{row.mode === "meeting" ? "회의" : "음성 메모"}</td><td>{time(row.duration)}</td>
              <td><Badge variant="outline">{labels[row.status] ?? row.status}</Badge></td>
              <td><Button size="sm" variant="outline" disabled={active || downloading} onClick={() => void start(i)}>이 녹음 전사</Button></td>
            </tr>)}</tbody>
          </table></CardContent>}
        </Card>
      </TabsContent>
      <TabsContent value="results" className="space-y-4">
        <h1 className="text-xl font-bold">결과</h1>
        <Card><CardHeader><CardTitle>{result?.title || "전사 결과"}</CardTitle>
          <CardDescription>{result ? `발언 ${result.utterances.length}개` : "녹음을 전사하면 여기에 표시됩니다."}</CardDescription></CardHeader>
          {result && <CardContent className="space-y-3">
            <div className="flex items-center gap-2">
              <select aria-label="저장 형식" value={format} onChange={(e) => setFormat(e.target.value)}>{["html", "md", "txt", "csv", "json"].map((x) => <option key={x} value={x}>{x.toUpperCase()}</option>)}</select>
              <Button onClick={() => void saveResult()}>결과 저장</Button>
            </div>
            {result.utterances.map((turn, i) => <article key={i} className={turn.speaker !== null && turn.speaker % 2 ? "ml-auto max-w-[85%] rounded-xl bg-muted p-3" : "mr-auto max-w-[85%] rounded-xl border p-3"}>
              <div className="flex gap-2 text-xs tabular-nums text-muted-foreground"><span>{time(turn.start)}</span>{turn.speaker !== null && <Badge variant="outline">화자 {turn.speaker}</Badge>}</div>
              <p className="mt-1 whitespace-pre-wrap break-words">{turn.text}</p>
            </article>)}
          </CardContent>}
        </Card>
      </TabsContent>
      <TabsContent value="device" className="space-y-4">
        <h1 className="text-xl font-bold">기기 연결</h1>
        <Firmware folder={folders?.firmware} />
        <Card><CardHeader><CardTitle>Wi-Fi 수신</CardTitle><CardDescription>수신기를 설정할 때 아래 경로를 수신 폴더로 사용하세요.</CardDescription></CardHeader>
          <CardContent className="space-y-2">{folders && <p className="break-all text-sm">{folders.recordings}</p>}<Button variant="outline" onClick={() => void chooseInbox()}>수신 폴더 선택</Button></CardContent></Card>
      </TabsContent>
      <TabsContent value="settings" className="space-y-4">
        <h1 className="text-xl font-bold">설정</h1>
        <FolderSettings folders={folders} onChange={(value) => {
          setFolders(value);
          setInbox(undefined);
          setRows([]);
        }} />
        <Card><CardHeader><CardTitle>전사와 회의 화자 구분</CardTitle><CardDescription>화자 구분은 회의에 적용됩니다.</CardDescription></CardHeader>
          <CardContent className="space-y-4">
            <div className="grid gap-3 sm:grid-cols-2">
              <label className="grid gap-1 text-sm">전사 모델<select value={model} onChange={(e) => setModel(e.target.value as ModelId)}>{Object.entries(models).map(([id, name]) => <option key={id} value={id}>{name}</option>)}</select></label>
              <label className="grid gap-1 text-sm">회의 화자 구분<select value={diarization} onChange={(e) => setDiarization(e.target.value)}><option value="none">사용 안 함</option><option value="nemotron">Nemotron</option><option value="sherpa-3dspeaker">sherpa-onnx + 3D-Speaker</option></select></label>
              <label className="grid gap-1 text-sm">전사 장치<input type="text" value={sttDevice} onChange={(e) => setSttDevice(e.target.value)} /></label>
              <label className="grid gap-1 text-sm">화자 구분 장치<input type="text" value={diarDevice} onChange={(e) => setDiarDevice(e.target.value)} /></label>
            </div>
            <div className="flex flex-wrap items-center gap-2">
              <Button variant="outline" disabled={downloading || active} onClick={() => void action(() => invoke("install_model", { id: model }))}>전사 모델 설치</Button>
              <Button variant="outline" disabled={downloading || active || diarization === "none"} onClick={() => void action(() => invoke("install_model", { id: diarization === "sherpa-3dspeaker" ? "sherpa" : diarization }))}>화자 구분 모델 설치</Button>
              {downloading && <Button variant="outline" onClick={() => void action(() => invoke("cancel", { download: true }))}>다운로드 취소</Button>}
              {worker.download !== "idle" && <span className="text-sm text-muted-foreground" role="status">{labels[worker.download]}</span>}
            </div>
          </CardContent>
        </Card>
      </TabsContent>
    </main>
  </Tabs>;
}

createRoot(document.getElementById("root")!).render(<App />);
