import { invoke, isTauri } from "@tauri-apps/api/core";
import { ask, open, save } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Firmware } from "./firmware";
import { DeviceFiles } from "./device-files";
import { DeviceManagement } from "./device-management";
import { SummarySettings } from "./summary-settings";
import { fileIn, FolderSettings, type Folders } from "./folders";
import "./index.css";

type Recording = { date: string; mode: string; duration: number; status: string; source_id?: string; title?: string; id?: string };
type Snapshot = { stage: string; download: string; error?: string };
type Result = { title: string; summary?: { summary: string; decisions: string[]; todos: string[] }; utterances: { start: number; speaker: number | null; text: string }[] };
const initial: Snapshot = { stage: "idle", download: "idle" };
const models = {
  "whisper-tiny": "Whisper tiny", "whisper-small": "Whisper small Q5",
  "whisper-medium": "Whisper medium Q5", "whisper-large-v3-turbo": "Whisper large-v3-turbo Q5",
  "whisper-large-v3": "Whisper large-v3 Q5", "cohere-nano": "Cohere Transcribe 2 Nano",
  "cohere-2": "Cohere Transcribe 2",
};
type ModelId = keyof typeof models;
type DeviceOption = { id: string; label: string };
type Hardware = { threads: number; memory_mib: number | null; adapters: string[]; stt_cpu: boolean; diar_cpu: boolean; stt: DeviceOption[]; diar: DeviceOption[] };
const cpu = { id: "cpu", label: "CPU" };
type Processing = { model: ModelId; diarization: string; sttDevice: string; diarDevice: string };
const diarLabels: Record<string, string> = { none: "사용 안 함", nemotron: "Nemotron", "sherpa-3dspeaker": "sherpa-onnx + 3D-Speaker" };
const labels: Record<string, string> = {
  idle: "대기 중", queued: "대기 중", transcribing: "전사 중", diarizing: "화자 구분 중",
  rendering: "결과 작성 중", completed: "완료", cancelled: "취소됨", failed: "실패",
  running: "다운로드 중", cancelling: "취소 중", received: "수신됨", done: "완료"
};
const time = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

function SectionHelp({ label, children }: { label: string; children: React.ReactNode }) {
  return <details className="rounded-lg border bg-card px-3 py-2 text-sm">
    <summary className="cursor-pointer font-medium">? {label}</summary>
    <p className="mt-2 text-muted-foreground">{children}</p>
  </details>;
}

function App() {
  const [tab, setTab] = useState("inbox");
  const [folders, setFolders] = useState<Folders>();
  const [inbox, setInbox] = useState<string>();
  const [rows, setRows] = useState<Recording[]>([]);
  const [renaming, setRenaming] = useState<{ id: string; title: string }>();
  const [recordingFilter, setRecordingFilter] = useState("all");
  const [model, setModel] = useState<ModelId>("cohere-nano");
  const [mode, setMode] = useState("memo");
  const [diarization, setDiarization] = useState("nemotron");
  const [sttDevice, setSttDevice] = useState("auto");
  const [diarDevice, setDiarDevice] = useState("auto");
  const [hardware, setHardware] = useState<Hardware>();
  const [detecting, setDetecting] = useState(false);
  const sttOptions = hardware?.stt ?? [];
  const diarOptions = diarization === "nemotron" ? (hardware?.diar ?? []) : [];
  const sttCpuAvailable = !model.startsWith("cohere") || hardware?.stt_cpu;
  const diarCpuAvailable = diarization !== "nemotron" || hardware?.diar_cpu;
  const recommendedStt = sttOptions[0] ?? cpu;
  const recommendedDiar = diarOptions[0] ?? cpu;

  async function inspectHardware() {
    if (!isTauri()) return;
    setDetecting(true);
    try { setHardware(await invoke<Hardware>("detect_hardware")); }
    catch (error) { setProcessingNotice(String(error)); }
    finally { setDetecting(false); }
  }
  const activeDevice = (value: string, options: DeviceOption[], recommended: DeviceOption) =>
    value === "auto" ? recommended.id : options.some((option) => option.id === value) ? value : cpu.id;
  const [worker, setWorker] = useState<Snapshot>(initial);
  const [result, setResult] = useState<Result>();
  const [format, setFormat] = useState("html");
  const [notice, setNotice] = useState("");
  const [inboxNotice, setInboxNotice] = useState("");
  const [processingNotice, setProcessingNotice] = useState("");
  const [starting, setStarting] = useState(false);
  const [summarizing, setSummarizing] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [downloadLabel, setDownloadLabel] = useState("");
  const [modelFiles, setModelFiles] = useState<{ model: string; diar: string; files: boolean[] }>();
  const diarId = diarization === "sherpa-3dspeaker" ? "sherpa" : diarization;
  const selectedFiles = modelFiles?.model === model && modelFiles.diar === diarId ? modelFiles.files : undefined;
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
    let current = true;
    const ids = diarId === "none" ? [model] : [model, diarId];
    void invoke<boolean[]>("model_files", { ids }).then((files) => {
      if (current) setModelFiles({ model, diar: diarId, files });
    }).catch(() => { if (current) setModelFiles(undefined); });
    return () => { current = false; };
  }, [model, diarId, worker.download]);

  function installModels(ids: string[], names: string[]) {
    void action(async () => {
      setInstalling(true);
      setProcessingNotice("");
      try {
        await invoke("install_model", { ids });
        setDownloadLabel(names.join(" + "));
        setWorker((previous) => ({ ...previous, download: "running" }));
      } finally { setInstalling(false); }
    });
  }

  useEffect(() => {
    if (!isTauri()) return;
    void inspectHardware();
    invoke<Folders>("folders").then(setFolders).catch((error) => setNotice(String(error)));
    invoke<Processing>("processing_settings").then((value) => {
      setModel(value.model);
      setDiarization(value.diarization);
      setSttDevice(value.sttDevice);
      setDiarDevice(value.diarDevice);
    }).catch((error) => setProcessingNotice(String(error)));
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
      let step = "rendering the recording page";
      try {
        const home = document.querySelector('[data-state="active"] h1');
        if (home?.textContent !== "녹음") throw new Error("recording page not rendered");
        step = "reading processor state";
        const snapshot = await invoke<Snapshot>("status");
        if (snapshot.stage !== "idle") throw new Error("processor not idle");
        step = "reading firmware state";
        const usb = await invoke<{ state: string }>("firmware_progress");
        if (usb.state !== "") throw new Error("unexpected firmware job");
        step = "enumerating USB ports";
        const devices = await invoke<{ ports: string[] }>("firmware_devices");
        if (!Array.isArray(devices.ports)) throw new Error("invalid port list");
      } catch (error) {
        await invoke("finish_window_smoke", { passed: false, step: `${step}: ${String(error)}` });
        return;
      }
      await invoke("finish_window_smoke", { passed: true, step: "recording page and Rust commands verified" });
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
    if (!folders || inbox || !isTauri()) return;
    let current = true;
    let pending = false;
    async function discoverInbox() {
      if (pending || !folders) return;
      pending = true;
      try {
        const data = await invoke<Recording[] | null>("open_saved_inbox");
        if (current && data) {
          setInbox(folders.recordings);
          setRows(data);
        }
      } catch (error) { if (current) setNotice(String(error)); }
      finally { pending = false; }
    }
    void discoverInbox();
    const timer = setInterval(() => void discoverInbox(), 5000);
    return () => { current = false; clearInterval(timer); };
  }, [folders, inbox]);

  useEffect(() => {
    if (!inbox || !isTauri()) return;
    let cancelled = false;
    let pending = false;
    const timer = setInterval(async () => {
      if (pending) return;
      pending = true;
      try {
        const data = await invoke<Recording[] | null>("refresh_inbox", { folder: inbox });
        if (!cancelled && data) setRows(data);
      } catch { /* Keep the last complete list until the receiver is readable again. */ }
      finally { pending = false; }
    }, 5000);
    return () => { cancelled = true; clearInterval(timer); };
  }, [inbox]);

  const readInbox = async (folder: string) => {
    setInboxNotice("");
    try {
      const data = await invoke<Recording[] | null>("open_inbox", { folder });
      setInbox(data ? folder : undefined);
      setRows(data ?? []);
      if (!data) setInboxNotice("이 폴더는 아직 수신기로 초기화되지 않았습니다. 기기 연결에서 Wi-Fi 수신 설정을 확인하세요.");
    } catch (error) { setInboxNotice(String(error)); }
  };

  const manageReceived = async (row: Recording, title: string | null) => {
    if (!row.id) return;
    try {
      const current = row.title || row.date.replace("T", " ");
      if (title === null && !await ask(`PC에서 ‘${current}’ WAV를 삭제할까요? 파일은 수신 폴더의 복구용 폴더로 이동합니다.`,
        { title: "PC 녹음 삭제", kind: "warning" })) return;
      const updated = await invoke<Recording[]>("manage_received", { id: row.id, title });
      setRows(updated);
      setRenaming(undefined);
      setInboxNotice(title === null ? "PC 녹음을 복구용 폴더로 옮겼습니다." : "PC에 표시할 이름을 변경했습니다.");
    } catch (error) { setInboxNotice(String(error)); }
  };

  const chooseInbox = () => action(async () => {
    const folder = await open({ title: "녹음 수신 폴더 선택", directory: true, defaultPath: inbox || folders?.recordings });
    if (typeof folder === "string") await readInbox(folder);
  });

  const saveProcessing = async () => {
    try {
      await invoke("save_processing_settings", { settings: { model, diarization, sttDevice, diarDevice } });
      setProcessingNotice("처리 기본값을 저장했습니다.");
    } catch (error) { setProcessingNotice(String(error)); }
  };

  const start = (receivedIndex?: number) => action(async () => {
    const audio = receivedIndex === undefined
      ? await open({ title: "전사할 녹음 선택", filters: [{ name: "음성 파일", extensions: ["wav", "m4a"] }] })
      : undefined;
    if (receivedIndex === undefined && typeof audio !== "string") return;
    const meeting = receivedIndex === undefined ? mode === "meeting" : rows[receivedIndex]?.mode === "meeting";
    if (selectedFiles?.[0] === false || (meeting && diarId !== "none" && selectedFiles?.[1] === false)) {
      setTab("settings");
      throw new Error("선택한 모델을 설치한 뒤 다시 전사하세요.");
    }
    if (hardware && (
      (activeDevice(sttDevice, sttOptions, recommendedStt) === "cpu" && !sttCpuAvailable) ||
      (meeting && activeDevice(diarDevice, diarOptions, recommendedDiar) === "cpu" && !diarCpuAvailable)
    )) {
      setTab("settings");
      throw new Error("선택한 모델의 실행 엔진을 준비한 뒤 사양을 다시 확인하세요.");
    }
    setStarting(true);
    try {
      await invoke("start_job", { job: { audio, receivedIndex, receivedId: receivedIndex === undefined ? undefined : rows[receivedIndex]?.id, model, mode, diarization,
        sttDevice: activeDevice(sttDevice, sttOptions, recommendedStt),
        diarDevice: activeDevice(diarDevice, diarOptions, recommendedDiar) } });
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
          <TabsTrigger value="inbox">녹음</TabsTrigger>
          <TabsTrigger value="results">결과</TabsTrigger>
          <TabsTrigger value="device">기기 연결</TabsTrigger>
          <TabsTrigger value="settings">설정</TabsTrigger>
        </TabsList>
        <div className="ml-auto flex gap-2">
          <Button variant="ghost" size="sm" onClick={() => void action(() => invoke("open_help", { page: "repository" }))}>GitHub</Button>
          <Button variant="ghost" size="sm" onClick={() => void action(() => invoke("open_help", { page: "releases" }))}>릴리즈</Button>
        </div>
      </div>
    </header>
    <main className="mx-auto w-full max-w-6xl space-y-4 px-5 py-6">
      <div role="status" aria-live="polite">{notice || worker.error ? <p className="rounded-lg border bg-card p-3 text-sm">{notice || worker.error}</p> : null}</div>
      <TabsContent value="inbox" className="space-y-4">
        <h1 className="text-xl font-bold">녹음</h1>
        <SectionHelp label="처음 사용하나요?">PC에 저장된 WAV·M4A를 바로 전사하거나, 기기 연결 탭에서 녹음기를 설정해 Wi-Fi로 녹음을 받으세요.</SectionHelp>
        <div className="grid gap-4 md:grid-cols-[2fr_1fr]">
          <Card>
            <CardHeader><CardTitle>파일 전사</CardTitle><CardDescription>PC에 있는 WAV·M4A 파일을 글로 옮깁니다.</CardDescription></CardHeader>
            <CardContent className="space-y-4">
              <label className="grid max-w-xs gap-1 text-sm">파일 문서 형식<select value={mode} onChange={(e) => setMode(e.target.value)}><option value="memo">음성 메모</option><option value="lecture">강연</option><option value="meeting">회의</option></select></label>
              <div className="flex flex-wrap gap-2">
              <Button onClick={() => void start()} disabled={active || downloading}>파일 전사</Button>

              <Button variant="outline" onClick={() => void action(() => invoke("cancel", { download: false }))} disabled={!active}>취소</Button>
              {!inbox && <Button variant="outline" onClick={() => setTab("device")}>녹음기 연결</Button>}
              </div>
            </CardContent>
          </Card>
          <Card>
            <CardHeader><CardTitle>처리 상태</CardTitle><CardDescription aria-live="polite">{labels[worker.stage]}</CardDescription></CardHeader>
            <CardContent className="space-y-2"><Badge variant="secondary">{models[model]}</Badge>
              <p className="text-sm text-muted-foreground">회의 화자 구분 · {diarLabels[diarization]}</p>
              {(selectedFiles?.[0] === false || (hardware && !sttCpuAvailable && !sttOptions.length)) &&
                <Button variant="outline" size="sm" onClick={() => setTab("settings")}>전사 준비</Button>}
            </CardContent>
          </Card>
        </div>
        <Card>
          <CardHeader><CardTitle>받은 녹음</CardTitle><CardDescription>{inbox ? `${rows.length}건` : "Wi-Fi 수신을 설정하면 기기에서 보낸 녹음이 표시됩니다."}</CardDescription></CardHeader>
          <CardContent className="flex flex-wrap gap-2">
            {inbox ? <Button variant="outline" size="sm" onClick={() => void readInbox(inbox)}>목록 새로고침</Button>
              : <Button variant="outline" size="sm" onClick={() => setTab("device")}>Wi-Fi 수신 설정</Button>}
            <Button variant="outline" size="sm" onClick={() => void chooseInbox()}>수신 폴더 선택</Button>
            {!!rows.length && <select aria-label="녹음 구분" value={recordingFilter} onChange={event => setRecordingFilter(event.target.value)}>
              <option value="all">전체</option><option value="personal">음성 메모</option><option value="meeting">회의</option>
            </select>}
            {inboxNotice && <p role="status" className="w-full text-sm">{inboxNotice}</p>}
          </CardContent>
          {rows.length > 0 && <CardContent className="overflow-x-auto"><table className="w-full text-left text-sm">
            <thead className="text-muted-foreground"><tr><th scope="col">시작</th><th scope="col">구분</th><th scope="col">길이</th><th scope="col">상태</th><th scope="col"><span className="sr-only">작업</span></th></tr></thead>
            <tbody>{rows.map((row, i) => (recordingFilter === "all" || row.mode === recordingFilter) && <tr key={row.id ?? i} className="border-t [&>td]:py-2 [&>td]:pr-3">
              <td>{row.title && <div className="font-medium">{row.title}</div>}{row.date.replace("T", " ")}</td><td>{row.mode === "meeting" ? "회의" : "음성 메모"}</td><td>{time(row.duration)}</td>
              <td><Badge variant="outline">{labels[row.status] ?? row.status}</Badge></td>
              <td><Button size="sm" variant="outline" disabled={active || downloading} onClick={() => void start(i)}>이 녹음 전사</Button>
                {row.id && (renaming?.id === row.id && renaming ? <form className="inline-flex flex-wrap gap-1" onSubmit={event => {
                  event.preventDefault(); void manageReceived(row, renaming.title.trim());
                }}>
                  <input className="w-40 rounded-md border px-2" aria-label="PC 표시 이름" value={renaming.title} maxLength={160}
                    onChange={event => setRenaming({ id: renaming.id, title: event.target.value })} />
                  <Button type="submit" size="sm" disabled={active}>저장</Button>
                  <Button type="button" size="sm" variant="outline" onClick={() => setRenaming(undefined)}>취소</Button>
                </form> : <><Button size="sm" variant="outline" disabled={active} onClick={() => setRenaming({ id: row.id!, title: row.title ?? "" })}>이름 변경</Button>
                  <Button size="sm" variant="outline" disabled={active} onClick={() => void manageReceived(row, null)}>PC에서 삭제</Button></>)}
              </td>
            </tr>)}</tbody>
          </table></CardContent>}
        </Card>
      </TabsContent>
      <TabsContent value="results" className="space-y-4">
        <h1 className="text-xl font-bold">결과</h1>
        <SectionHelp label="결과 저장 방법">공유용은 HTML, 문서 편집용은 Markdown, 표 작업은 CSV를 선택하세요. AI 요약을 사용하려면 설정에서 요약 서버를 연결하세요.</SectionHelp>
        <Card><CardHeader><CardTitle>{result?.title || "전사 결과"}</CardTitle>
          <CardDescription>{result ? `발언 ${result.utterances.length}개` : "녹음을 전사하면 여기에 표시됩니다."}</CardDescription></CardHeader>
          {result && <CardContent className="space-y-3">
            <div className="flex items-center gap-2">
              <select aria-label="저장 형식" value={format} onChange={(e) => setFormat(e.target.value)}>{["html", "md", "txt", "csv", "json"].map((x) => <option key={x} value={x}>{x.toUpperCase()}</option>)}</select>
              <Button onClick={() => void saveResult()}>결과 저장</Button>
              <Button variant="outline" disabled={summarizing} onClick={() => void action(async () => {
                const { destination } = await invoke<{ destination?: string }>("summary_settings", { provider: null });
                if (!destination) { setTab("settings"); throw new Error("먼저 AI 요약 서버를 설정하세요."); }
                if (!window.confirm(`전사 내용을 ${destination}에 보내 요약하시겠습니까?`)) return;
                setSummarizing(true);
                try { setResult(await invoke<Result>("summarize_result", { destination })); }
                finally { setSummarizing(false); }
              })}>{summarizing ? "요약 중…" : "AI 요약"}</Button>
            </div>
            {result.summary && <section className="space-y-2 rounded-lg border p-3 text-sm">
              <h2 className="font-medium">요약</h2><p className="whitespace-pre-wrap">{result.summary.summary}</p>
              {result.summary.decisions.length > 0 && <ul className="list-disc pl-5">{result.summary.decisions.map((item, index) => <li key={index}>{item}</li>)}</ul>}
              {result.summary.todos.length > 0 && <ul className="list-disc pl-5">{result.summary.todos.map((item, index) => <li key={index}>{item}</li>)}</ul>}
            </section>}
            {result.utterances.map((turn, i) => <article key={i} className={turn.speaker !== null && turn.speaker % 2 ? "ml-auto max-w-[85%] rounded-xl bg-muted p-3" : "mr-auto max-w-[85%] rounded-xl border p-3"}>
              <div className="flex gap-2 text-xs tabular-nums text-muted-foreground"><span>{time(turn.start)}</span>{turn.speaker !== null && <Badge variant="outline">화자 {turn.speaker}</Badge>}</div>
              <p className="mt-1 whitespace-pre-wrap break-words">{turn.text}</p>
            </article>)}
          </CardContent>}
        </Card>
      </TabsContent>
      <TabsContent value="device" className="space-y-4">
        <h1 className="text-xl font-bold">기기 연결</h1>
        <SectionHelp label="녹음기 연결 방법">펌웨어 설치는 아래 USB 펌웨어 메뉴를 사용하세요. 설치한 뒤에는 USB로 설정하거나, USB를 분리하고 두 버튼을 함께 눌러 휴대폰에서 QR로 설정할 수 있습니다.</SectionHelp>
        <DeviceManagement />
        <DeviceFiles receivedIds={new Set(rows.flatMap(row => row.source_id ? [row.source_id] : []))} />
        <Card>
          <CardHeader><CardTitle>Wi-Fi 녹음 수신</CardTitle>
            <CardDescription>{inbox ? "수신 목록을 열었습니다. 현재 기기 연결 여부는 수신기에서 확인하세요." : "수신 폴더가 아직 준비되지 않았습니다."}</CardDescription>
          </CardHeader>
          <CardContent className="space-y-3">
            {folders && <div><p className="text-sm font-medium">수신 폴더</p><p className="break-all text-sm text-muted-foreground">{inbox || folders.recordings}</p></div>}
            <details className="rounded-lg border p-3 text-sm">
              <summary className="cursor-pointer font-medium">Wi-Fi 수신 설정 방법</summary>
              <ol className="mt-2 list-decimal space-y-1 pl-5">
                <li>PC와 녹음기를 같은 로컬 네트워크에 연결합니다.</li>
                <li>ZIP의 지원 폴더에 있는 수신기 연결 안내에 따라 수신기를 실행하고 기기용 토큰과 인증서 지문을 발급합니다.</li>
                <li>USB 기기 관리 또는 휴대폰 QR 설정에서 Wi-Fi와 수신 서버 정보를 입력합니다.</li>
                <li>시험 녹음을 보낸 뒤 아래 버튼으로 실제 수신 폴더를 엽니다.</li>
              </ol>
            </details>
            <Button variant="outline" onClick={() => void chooseInbox()}>수신 폴더 선택</Button>
            {inboxNotice && <p role="status" className="text-sm">{inboxNotice}</p>}
          </CardContent>
        </Card>
        <details className="rounded-xl border bg-card p-4">
          <summary className="cursor-pointer font-medium">USB 펌웨어 백업과 설치</summary>
          <div className="mt-4"><Firmware folder={folders?.firmware} /></div>
        </details>
      </TabsContent>
      <TabsContent value="settings" className="space-y-4">
        <h1 className="text-xl font-bold">설정</h1>
        <SectionHelp label="전사와 화자 구분 준비">음성 메모와 강연은 전사 모델만 사용합니다. 회의는 화자 구분 모델을 추가로 사용할 수 있습니다.</SectionHelp>
        <Card><CardHeader><CardTitle>전사와 회의 화자 구분</CardTitle><CardDescription>화자 구분은 회의에 적용됩니다.</CardDescription></CardHeader>
          <CardContent className="space-y-4">
            <div className="grid gap-3 sm:grid-cols-2">
              <label className="grid gap-1 text-sm">전사 모델<select value={model} onChange={(e) => setModel(e.target.value as ModelId)}>{Object.entries(models).map(([id, name]) => <option key={id} value={id}>{name}{id === "cohere-nano" ? " · 권장" : ""}</option>)}</select>
                {selectedFiles && <span className="text-muted-foreground">{selectedFiles[0] ? "모델 파일 있음" : "모델 파일 설치 필요"}</span>}
              </label>
              <label className="grid gap-1 text-sm">회의 화자 구분<select value={diarization} onChange={(e) => setDiarization(e.target.value)}><option value="none">사용 안 함</option><option value="nemotron">Nemotron · 권장</option><option value="sherpa-3dspeaker">sherpa-onnx + 3D-Speaker</option></select>
                {selectedFiles && diarId !== "none" && <span className="text-muted-foreground">{selectedFiles[1] ? "모델 파일 있음" : "모델 파일 설치 필요"}</span>}
              </label>
            </div>
            {hardware && ((!sttCpuAvailable && !sttOptions.length) || (!diarCpuAvailable && !diarOptions.length)) &&
              <div className="flex flex-wrap items-center gap-2 text-sm">
                <p>{!sttCpuAvailable && !sttOptions.length ? "Cohere 전사에는 CrispASR 엔진이 필요합니다. " : ""}
                  {!diarCpuAvailable && !diarOptions.length ? "Nemotron에는 NeMo-Speech.cpp 엔진이 필요합니다." : ""}</p>
                <Button variant="outline" size="sm" onClick={() => void action(() => invoke("open_help", { page: "engines" }))}>엔진 설치 안내</Button>
              </div>}
            <details className="rounded-lg border p-3">
              <summary className="cursor-pointer text-sm font-medium">고급 · 처리 장치</summary>
              <div className="my-2 flex flex-wrap items-center gap-2 text-sm">
                <Button variant="outline" size="sm" disabled={detecting} onClick={() => void inspectHardware()}>{detecting ? "장치 확인 중…" : "사양 다시 확인"}</Button>
                {hardware && <span>CPU 논리 코어 {hardware.threads}개{hardware.memory_mib ? ` · RAM ${(hardware.memory_mib / 1024).toFixed(1)} GiB` : ""} · {hardware.adapters.join(", ") || "OS에서 GPU를 확인하지 못했습니다."}</span>}
              </div>
              <p className="my-2 text-sm text-muted-foreground">자동은 엔진에서 확인한 CUDA, Vulkan, CPU 순으로 선택합니다. GPU가 장착되어도 엔진이나 드라이버가 준비되기 전에는 선택할 수 없습니다.</p>
              <div className="grid gap-3 sm:grid-cols-2">
                {[
                  { label: "전사 장치", value: sttDevice, set: setSttDevice, options: sttOptions, recommended: recommendedStt, cpuAvailable: sttCpuAvailable },
                  { label: "화자 구분 장치", value: diarDevice, set: setDiarDevice, options: diarOptions, recommended: recommendedDiar, cpuAvailable: diarCpuAvailable },
                ].map(({ label, value, set, options, recommended, cpuAvailable }) => {
                  const unavailable = value !== "auto" && value !== "cpu" && !options.some((option) => option.id === value);
                  return <label className="grid gap-1 text-sm" key={label}>{label}
                    <select value={value} onChange={(e) => set(e.target.value)}>
                      <option value="auto">자동 · {recommended.id === "cpu" && !cpuAvailable && hardware ? "엔진 설치 필요" : recommended.label}</option>
                      {[cpu, ...options].map((option) => <option key={option.id} value={option.id} disabled={option.id === "cpu" && !cpuAvailable && !!hardware}>{option.label}{option.id === "cpu" && !cpuAvailable && hardware ? " · 엔진 설치 필요" : ""}</option>)}
                      {unavailable && <option value={value} disabled>{value} · 현재 사용 불가, CPU 사용</option>}
                    </select>
                  </label>;
                })}
              </div>
            </details>
            <div className="flex flex-wrap items-center gap-2">
              <Button onClick={() => void saveProcessing()}>처리 기본값 저장</Button>
              <Button variant="outline" disabled={installing || downloading || active} onClick={() => installModels([model], [models[model]])}>{models[model]} 설치</Button>
              {diarId !== "none" && <>
                <Button variant="outline" disabled={installing || downloading || active} onClick={() => installModels([diarId], [diarLabels[diarization]])}>{diarLabels[diarization]} 설치</Button>
                <Button variant="outline" disabled={installing || downloading || active} onClick={() => installModels([model, diarId], [models[model], diarLabels[diarization]])}>선택한 모델 둘 다 설치</Button>
              </>}
              {downloading && <Button variant="outline" onClick={() => void action(() => invoke("cancel", { download: true }))}>다운로드 취소</Button>}
              {processingNotice && <p role="status" className="basis-full text-sm">{processingNotice}</p>}
              {worker.download !== "idle" && <span className="basis-full text-sm text-muted-foreground" role="status">{downloadLabel && `${downloadLabel} · `}{labels[worker.download]}</span>}
            </div>
          </CardContent>
        </Card>
        <FolderSettings folders={folders} onChange={(value) => {
          setFolders(value);
          setInbox(undefined);
          setRows([]);
        }} />
        <SummarySettings />
      </TabsContent>
    </main>
  </Tabs>;
}

createRoot(document.getElementById("root")!).render(<App />);
