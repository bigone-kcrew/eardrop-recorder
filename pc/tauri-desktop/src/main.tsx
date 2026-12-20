import { invoke, isTauri } from "@tauri-apps/api/core";
import { ask, open, save } from "@tauri-apps/plugin-dialog";
import { useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { DropdownMenu } from "radix-ui";
import { Badge } from "@/components/ui/badge";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";
import { Tabs, TabsContent, TabsList, TabsTrigger } from "@/components/ui/tabs";
import { Help } from "./help";
import recorderIcon from "./recorder.png";
import { Firmware } from "./firmware";
import { DeviceFiles } from "./device-files";
import { DeviceManagement } from "./device-management";
import { WifiReceiver } from "./wifi-receiver";
import { SummarySettings } from "./summary-settings";
import { fileIn, FolderSettings, type Folders } from "./folders";
import "./index.css";

type Recording = { date: string; mode: string; duration: number; status: string; source_id?: string; title?: string; id?: string };
type LocalAudio = { path: string; title: string; source_id?: string; mode: string; date: string; duration: number; bytes?: number; markers?: number[]; markers_truncated?: boolean };
type DeviceRecording = { id: string; path: string; title: string; mode: string; date: string; duration: number; bytes: number; state: string; markers?: number[] };
type DeviceLink = { kind: "usb"; port: string } | { kind: "wifi" };
type Catalog = { recordings: DeviceRecording[]; next: string | null; usb_only?: boolean };
function ignoredImports(): string[] {
  try {
    const stored: unknown = JSON.parse(localStorage.getItem("eardrop.ignoredImports") ?? "[]");
    return Array.isArray(stored) ? stored.filter((key): key is string => typeof key === "string") : [];
  } catch { return []; }
}
const deviceKey = (mode: string, id?: string) => id ? `${mode}:${id}` : "";
type TranscriptionTask = { key: string; date: string; index?: number; file?: LocalAudio };
type JobOutcome = { stage: "failed" | "cancelled"; error?: string };
type Snapshot = { stage: string; download: string; error?: string };
const initial: Snapshot = { stage: "idle", download: "idle" };
const models = {
  "whisper-tiny": "Whisper tiny", "whisper-small": "Whisper small Q5",
  "whisper-medium": "Whisper medium Q5", "whisper-large-v3-turbo": "Whisper large-v3-turbo Q5",
  "whisper-large-v3": "Whisper large-v3 Q5", "cohere-nano": "Cohere Transcribe 2 Nano",
  "cohere-2": "Cohere Transcribe 2",
};
type ModelId = keyof typeof models;
type DeviceOption = { id: string; label: string };
type Hardware = { threads: number; memory_mib: number | null; adapters: string[]; stt_cpu: boolean; diar_cpu: boolean; stt_cpu_path?: string; diar_cpu_path?: string; stt_cpu_error?: string; diar_cpu_error?: string; stt: DeviceOption[]; diar: DeviceOption[] };
const cpu = { id: "cpu", label: "CPU" };
type Processing = { model: ModelId; diarization: string; sttDevice: string; diarDevice: string };
const diarLabels: Record<string, string> = { none: "사용 안 함", nemotron: "Nemotron", "sherpa-3dspeaker": "sherpa-onnx + 3D-Speaker" };
const labels: Record<string, string> = {
  idle: "대기 중", queued: "대기 중", transcribing: "전사 중", diarizing: "화자 구분 중",
  rendering: "결과 작성 중", completed: "완료", cancelled: "취소됨", failed: "실패",
  running: "다운로드 중", cancelling: "취소 중", received: "수신됨", done: "완료"
};
const time = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;

function recordingTitle(title: string | undefined, date: string, mode: string) {
  if (title && !/^[0-9a-f]{32}(?:\.wav)?$/i.test(title)) return title;
  return date ? (mode === "meeting" ? "회의 녹음" : "음성 메모") : "시각 미상 녹음";
}

function RecordingMenu({ rename, remove, removeLabel, disabled }: {
  rename: () => void; remove: () => void; removeLabel: string; disabled: boolean;
}) {
  return <DropdownMenu.Root>
    <DropdownMenu.Trigger asChild><Button variant="ghost" size="sm" aria-label="녹음 관리" title="녹음 관리" disabled={disabled}>···</Button></DropdownMenu.Trigger>
    <DropdownMenu.Portal><DropdownMenu.Content align="end" sideOffset={4} className="recording-menu">
      <DropdownMenu.Item onSelect={rename}>이름 변경</DropdownMenu.Item>
      <DropdownMenu.Item onSelect={remove}>{removeLabel}</DropdownMenu.Item>
    </DropdownMenu.Content></DropdownMenu.Portal>
  </DropdownMenu.Root>;
}

function App() {
  const [tab, setTab] = useState("inbox");
  const [section, setSection] = useState("processing");
  const [deviceSection, setDeviceSection] = useState("connection");
  const [local, setLocal] = useState<LocalAudio[]>([]);
  const [deviceRows, setDeviceRows] = useState<DeviceRecording[]>([]);
  const [usbOnly, setUsbOnly] = useState(false);
  const [deviceLink, setDeviceLink] = useState<DeviceLink>();
  const [usbPort, setUsbPort] = useState("");
  const [ports, setPorts] = useState<string[]>([]);
  const [syncMessage, setSyncMessage] = useState("");
  const [usbState, setUsbState] = useState<"checking" | "offline" | "choose" | "unresponsive" | "online" | "paused">("checking");
  const [importing, setImporting] = useState("");
  const [autoImport, setAutoImport] = useState(() => localStorage.getItem("eardrop.autoImport") !== "off");
  const [autoTranscribe, setAutoTranscribe] = useState(() => localStorage.getItem("eardrop.autoTranscribe") === "on");
  const [autoExport, setAutoExport] = useState(() => localStorage.getItem("eardrop.autoExport") === "on");
  const autoExportRef = useRef(autoExport);
  autoExportRef.current = autoExport;
  const [batch, setBatch] = useState(false);
  const [pausedQueue, setPausedQueue] = useState(false);
  const [settling, setSettling] = useState(false);
  const [outcomes, setOutcomes] = useState<Record<string, JobOutcome>>(() => {
    try { return JSON.parse(localStorage.getItem("eardrop.transcriptionOutcomes") ?? "{}") ?? {}; }
    catch { return {}; }
  });
  useEffect(() => {
    localStorage.setItem("eardrop.transcriptionOutcomes", JSON.stringify(outcomes));
  }, [outcomes]);
  const attempted = useRef(new Set<string>());
  const [documentModes, setDocumentModes] = useState<Record<string, string>>({});
  const [jobKey, setJobKey] = useState("");
  const [documents, setDocuments] = useState(new Set<string>());
  const [openedDocument, setOpenedDocument] = useState("");
  const [reportBack, setReportBack] = useState("results");
  const [localReady, setLocalReady] = useState(false);
  const [libraryReady, setLibraryReady] = useState(false);
  const syncLock = useRef(false);
  const failedImport = useRef(new Set<string>());
  const failedCleanup = useRef(new Set<string>());
  const copies = new Set(local.map(row => deviceKey(row.mode, row.source_id)).filter(Boolean));

  const [folders, setFolders] = useState<Folders>();
  const [inbox, setInbox] = useState<string>();
  const [rows, setRows] = useState<Recording[]>([]);
  const receivedKeys = new Set(rows.map(row => deviceKey(row.mode, row.source_id)).filter(Boolean));
  const manuallyRemoved = useRef(new Set(ignoredImports()));
  function ignoreAutomaticImport(mode: string, sourceId?: string) {
    if (!sourceId) return;
    manuallyRemoved.current.add(deviceKey(mode, sourceId));
    localStorage.setItem("eardrop.ignoredImports", JSON.stringify([...manuallyRemoved.current]));
  }
  const deviceByKey = new Map(deviceRows.map(row => [deviceKey(row.mode, row.id), row] as const));
  const statusText = (mode: string, id?: string) => {
    const row = deviceByKey.get(deviceKey(mode, id));
    return row?.state === "sent" ? "서버 전송 완료" : row?.state === "conflict" ? "서버 전송 충돌" : row ? "서버 전송 대기" : "";
  };
  const [renaming, setRenaming] = useState<{ id: string; title: string }>();
  const [recordingFilter, setRecordingFilter] = useState("all");
  const [model, setModel] = useState<ModelId>("cohere-nano");
  const [mode, setMode] = useState("memo");
  const [diarization, setDiarization] = useState("nemotron");
  const [sttDevice, setSttDevice] = useState("auto");
  const [diarDevice, setDiarDevice] = useState("auto");
  const [hardware, setHardware] = useState<Hardware>();
  const [detecting, setDetecting] = useState(false);
  const [engineFolder, setEngineFolder] = useState("");
  const [installingEngine, setInstallingEngine] = useState("");
  const [removeAfterCopy, setRemoveAfterCopy] = useState(() => localStorage.getItem("eardrop.removeAfterCopy") === "on");
  const sttOptions = hardware?.stt ?? [];
  const diarOptions = diarization === "nemotron" ? (hardware?.diar ?? []) : [];
  const sttCpuAvailable = !model.startsWith("cohere") || hardware?.stt_cpu;
  const diarCpuAvailable = diarization !== "nemotron" || hardware?.diar_cpu;
  const recommendedStt = sttOptions[0] ?? cpu;
  const recommendedDiar = diarOptions[0] ?? cpu;

  async function inspectHardware() {
    if (!isTauri()) return;
    setDetecting(true);
    try {
      const folder = await invoke<string>("engine_folder");
      setEngineFolder(folder);
      const capabilities = await invoke<Hardware>("detect_hardware");
      setHardware(capabilities);
      return capabilities;
    }
    catch (error) { setProcessingNotice(String(error)); }
    finally { setDetecting(false); }
  }
  async function chooseEngines() {
    const folder = await open({ title: "엔진 폴더 선택", directory: true, defaultPath: engineFolder || undefined });
    if (typeof folder !== "string") return;
    await invoke("set_engine_folder", { folder });
    await inspectHardware();
  }

  async function installEngine(packageName: string) {
    setInstallingEngine(packageName);
    setProcessingNotice("공식 CPU 엔진을 내려받는 중…");
    try {
      await invoke("install_cpu_engine", { package: packageName });
      const checked = await inspectHardware();
      const ready = packageName === "crispasr" ? checked?.stt_cpu : checked?.diar_cpu;
      setProcessingNotice(ready ? "엔진 설치와 실행 확인을 마쳤습니다." : "엔진 파일을 설치했습니다. 실행 진단 결과를 확인하세요.");
    } catch (error) { setProcessingNotice(String(error)); }
    finally { setInstallingEngine(""); }
  }

  const activeDevice = (value: string, options: DeviceOption[], recommended: DeviceOption) =>
    value === "auto" ? recommended.id : options.some((option) => option.id === value) ? value : cpu.id;
  const [worker, setWorker] = useState<Snapshot>(initial);
  const reportFrame = useRef<HTMLIFrameElement>(null);
  useEffect(() => {
    const receive = (event: MessageEvent) => {
      const frame = reportFrame.current?.contentWindow;
      if (!openedDocument || !frame || event.source !== frame || event.origin !== "null" ||
          event.data?.type !== "eardrop-save-edits") return;
      void invoke("save_document_edits", { id: openedDocument, edits: event.data.edits }).then(
        () => frame.postMessage({ type: "eardrop-edits-saved" }, "*"),
        error => frame.postMessage({ type: "eardrop-edits-saved", error: String(error) }, "*"),
      );
    };
    window.addEventListener("message", receive);
    return () => window.removeEventListener("message", receive);
  }, [openedDocument]);

  const [reportUrl, setReportUrl] = useState("");
  const [reportVersion, setReportVersion] = useState(0);
  const [format, setFormat] = useState("html");
  const [audioMode, setAudioMode] = useState("embedded");
  const [notice, setNotice] = useState("");
  const [inboxNotice, setInboxNotice] = useState("");
  const [processingNotice, setProcessingNotice] = useState("");
  const [starting, setStarting] = useState(false);
  const startLock = useRef(false);
  const statusGeneration = useRef(0);
  const [summarizing, setSummarizing] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [downloadLabel, setDownloadLabel] = useState("");
  const [modelFiles, setModelFiles] = useState<{ model: string; diar: string; files: boolean[] }>();
  const diarId = diarization === "sherpa-3dspeaker" ? "sherpa" : diarization;
  const [modelSizes, setModelSizes] = useState<Record<string, number>>({});
  useEffect(() => {
    if (!isTauri()) return;
    const ids = [...Object.keys(models), "nemotron", "sherpa"];
    void Promise.all(ids.map(async id => [id, await invoke<number>("model_size", { id })] as const))
      .then(entries => setModelSizes(Object.fromEntries(entries))).catch(() => {});
  }, []);
  const sizeHint = (id: string) => modelSizes[id] ? ` · 다운로드 ${Math.ceil(modelSizes[id] / 1_000_000).toLocaleString()} MB` : "";
  const recommendedModel = hardware && ((hardware.memory_mib ?? 0) < 4096 || (!hardware.stt_cpu && !hardware.stt.length))
    ? "whisper-tiny" : "cohere-nano";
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
      if (polling || startLock.current) return;
      polling = true;
      const generation = statusGeneration.current;
      try {
        const next = await invoke<Snapshot>("status");
        if (current && generation === statusGeneration.current) setWorker(next);
      } catch (error) { if (current) setNotice(String(error)); }
      finally { polling = false; }
    }
    void poll();
    void invoke<boolean>("window_smoke_enabled").then(async (enabled) => {
      if (!enabled) return;
      let step = "rendering the recording page";
      try {
        const home = document.querySelector('[data-state="active"] h1');
        if (home?.textContent !== "녹음 목록") throw new Error("recording page not rendered");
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
    if (!jobKey) return;
    if (worker.stage === "failed" || worker.stage === "cancelled") {
      const stage = worker.stage;
      setOutcomes(previous => ({ ...previous, [jobKey]: { stage, error: worker.error } }));
      setJobKey("");
      if (stage === "cancelled") { setBatch(false); setPausedQueue(true); }
      return;
    }
    if (worker.stage !== "completed") return;
    let current = true;
    setSettling(true);
    invoke<string | null>("transcript", { autoExport: autoExportRef.current }).then(warning => {
      if (!current) return;
      setDocuments(previous => new Set([...previous, jobKey]));
      if (warning) setNotice(warning);
    }).catch(error => {
      if (current) setOutcomes(previous => ({ ...previous, [jobKey]: { stage: "failed", error: String(error) } }));
    }).finally(() => {
      if (current) { setSettling(false); setJobKey(""); }
    });
    return () => { current = false; };
  }, [worker.stage, worker.error, jobKey]);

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
        if (current) setLibraryReady(true);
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

  useEffect(() => {
    if (!isTauri()) return;
    void invoke<LocalAudio[]>("local_recordings").then(data => {
      setLocal(data); setLocalReady(true);
    }).catch(error => setNotice(String(error)));
  }, []);


  const [loadedDocumentKeys, setLoadedDocumentKeys] = useState<string>();
  const documentKeys = JSON.stringify([...rows.map(row => row.source_id ? deviceKey(row.mode, row.source_id) : row.id), ...local.map(row => row.source_id ? deviceKey(row.mode, row.source_id) : row.path)].filter(Boolean).sort());
  const documentReady = loadedDocumentKeys === documentKeys;
  useEffect(() => {
    if (!isTauri()) return;
    let current = true;
    void invoke<string[]>("available_documents", { ids: JSON.parse(documentKeys) }).then(ids => {
      if (current) {
        setDocuments(previous => new Set([...previous, ...ids]));
        setLoadedDocumentKeys(documentKeys);
      }
    }).catch(error => { if (current) setNotice(String(error)); });
    return () => { current = false; };
  }, [documentKeys]);

  function openDocument(id: string) {
    return action(async () => {
      const url = await invoke<string>("document_preview", { id });
      setOpenedDocument(id);
      setReportBack(tab === "inbox" ? "inbox" : "results");
      setReportUrl(url);
      setTab("report");
    });
  }

  async function syncDevice(link: DeviceLink) {
    if (syncLock.current) return;
    syncLock.current = true;
    try {
      const recordings: DeviceRecording[] = [];
      let after = "";
      let pcOnly = false;
      do {
        const page = await invoke<Catalog>("device_catalog", { connection: link, after });
        if (!after) pcOnly = link.kind === "usb" && page.usb_only === true;
        recordings.push(...page.recordings);
        if (!page.next || page.next <= after) break;
        after = page.next;
      } while (true);
      if (link.kind === "usb" && (deviceLink?.kind !== "usb" || deviceLink.port !== link.port)) {
        failedImport.current.clear();
        failedCleanup.current.clear();
      }
      setDeviceRows(recordings);
      setUsbOnly(pcOnly);
      setDeviceLink(link);
      setUsbState(link.kind === "usb" ? "online" : "paused");
      setSyncMessage("");
    } catch (error) {
      if (link.kind === "usb") setUsbState("unresponsive");
      setDeviceRows([]);
      setDeviceLink(undefined);
      setSyncMessage(String(error));
    } finally { syncLock.current = false; }
  }

  useEffect(() => {
    if (!isTauri() || !navigator.userAgent.includes("Windows")) { setUsbState("offline"); return; }
    let current = true;
    let scanning = false;
    async function scan() {
      if (scanning || syncLock.current) return;
      scanning = true;
      try {
        const data = await invoke<{ ports: string[] }>("firmware_devices");
        if (!current) return;
        setPorts(data.ports);
        const port = data.ports.includes(usbPort) ? usbPort : data.ports.length === 1 ? data.ports[0] : "";
        if (!port) {
          setUsbState(data.ports.length ? "choose" : "offline");
          if (deviceLink?.kind !== "wifi") { setDeviceRows([]); setDeviceLink(undefined); setSyncMessage(""); }
        } else if (deviceLink?.kind === "wifi" && !usbPort) {
          setUsbState("paused");
        } else if (tab !== "device" || deviceSection === "connection") {
          await syncDevice({ kind: "usb", port });
        } else {
          setUsbState(previous => previous === "unresponsive" || (deviceLink?.kind === "usb" && deviceLink.port === port && previous === "online") ? previous : "paused");
        }
      } catch (error) {
        if (current) { setUsbState("unresponsive"); setSyncMessage(String(error)); }
      } finally { scanning = false; }
    }
    void scan();
    const timer = setInterval(() => void scan(), 12000);
    return () => { current = false; clearInterval(timer); };
  }, [tab, deviceSection, usbPort, deviceLink?.kind]);

  async function importRecording(row: DeviceRecording, link: DeviceLink) {
    if (syncLock.current) return;
    syncLock.current = true;
    const key = deviceKey(row.mode, row.id);
    setImporting(key);
    try {
      await invoke("import_device_recording", { connection: link, item: row });
      failedImport.current.delete(key);
    } catch (error) {
      failedImport.current.add(key);
      setSyncMessage(String(error));
    } finally {
      try { setLocal(await invoke<LocalAudio[]>("local_recordings")); }
      catch (error) { setSyncMessage(String(error)); }
      setImporting(""); syncLock.current = false;
    }
  }

  useEffect(() => {
    if (!libraryReady || !localReady || (tab === "device" && deviceSection !== "connection") || deviceLink?.kind !== "usb" || importing || syncLock.current) return;
    const link = deviceLink;
    const sent = usbOnly || removeAfterCopy ? deviceRows.find(row => {
      const key = deviceKey(row.mode, row.id);
      return (usbOnly ? copies.has(key) : row.state === "sent" && (receivedKeys.has(key) || copies.has(key))) && !failedCleanup.current.has(key);
    }) : undefined;
    if (sent) {
      const key = deviceKey(sent.mode, sent.id);
      syncLock.current = true;
      setImporting(key);
      void invoke("manage_device_recording", { connection: link, item: sent, title: null, usbOnly })
        .then(() => setDeviceRows(previous => previous.filter(row => deviceKey(row.mode, row.id) !== key)))
        .catch(error => {
          failedCleanup.current.add(key);
          setSyncMessage(`기기 원본을 정리하지 못했습니다. ${String(error)}`);
        })
        .finally(() => { syncLock.current = false; setImporting(""); });
      return;
    }
    if (!autoImport) return;
    const next = deviceRows.find(row => {
      const key = deviceKey(row.mode, row.id);
      return !receivedKeys.has(key) && !copies.has(key) && !failedImport.current.has(key) && !manuallyRemoved.current.has(key);
    });
    if (next) void importRecording(next, deviceLink);
  }, [autoImport, removeAfterCopy, usbOnly, tab, deviceSection, deviceLink, deviceRows, local, rows, importing, libraryReady, localReady]);

  function openRecorderSettings() { setDeviceSection("connection"); setTab("device"); }
  function openModels() { setSection("processing"); setTab("settings"); }
  const browseAudio = () => action(async () => {
    const path = await open({ title: "음성 파일 열기", filters: [{ name: "음성 파일", extensions: ["wav", "m4a"] }] });
    if (typeof path !== "string") return;
    await invoke("remember_audio", { path, mode });
    setLocal(await invoke<LocalAudio[]>("local_recordings"));
  });

  const readInbox = async (folder: string) => {
    setInboxNotice("");
    try {
      const data = await invoke<Recording[] | null>("open_inbox", { folder });
      setInbox(data ? folder : undefined);
      setRows(data ?? []);
      if (!data) setInboxNotice("이 폴더는 아직 수신기로 초기화되지 않았습니다. 설정 → 녹음기에서 Wi-Fi 수신 설정을 확인하세요.");
    } catch (error) { setInboxNotice(String(error)); }
  };

  const manageLocal = (row: LocalAudio, title: string | null) => action(async () => {
    if (title === null) {
      const message = row.source_id ? "가져온 WAV를 복구용 폴더로 이동할까요?" : "목록에서 이 파일을 뺄까요? 원본 파일은 그대로 보관됩니다.";
      if (!await ask(message, { title: row.title, kind: "warning" })) return;
      await invoke("forget_local_audio", { path: row.path });
      ignoreAutomaticImport(row.mode, row.source_id);
    } else {
      await invoke("rename_local_audio", { path: row.path, title });
    }
    setRenaming(undefined);
    setLocal(await invoke<LocalAudio[]>("local_recordings"));
  });

  const manageReceived = async (row: Recording, title: string | null) => {
    if (!row.id) return;
    try {
      const current = row.title || row.date.replace("T", " ");
      if (title === null && !await ask(`PC에서 ‘${current}’ WAV를 삭제할까요? 파일은 수신 폴더의 복구용 폴더로 이동합니다.`,
        { title: "PC 녹음 삭제", kind: "warning" })) return;
      const updated = await invoke<Recording[]>("manage_received", { id: row.id, title });
      if (title === null) ignoreAutomaticImport(row.mode, row.source_id);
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

  const start = (receivedIndex?: number, file?: LocalAudio, automatic = false) => action(async () => {
    const audio = file?.path;
    if (receivedIndex === undefined && !audio) return;
    const row = receivedIndex === undefined ? undefined : rows[receivedIndex];
    const id = file ? (deviceKey(file.mode, file.source_id) || file.path)
      : row ? deviceKey(row.mode, row.source_id) || row.id : undefined;
    if (!id) throw new Error("녹음을 다시 선택하세요.");
    const documentMode = documentModes[id] ?? ((file?.mode ?? row?.mode) === "meeting" ? "meeting" : "memo");
    const meeting = documentMode === "meeting";
    if (startLock.current || active || settling || jobKey) return;
    startLock.current = true;
    statusGeneration.current++;
    setStarting(true);
    try {
      if (selectedFiles?.[0] === false || (meeting && diarId !== "none" && selectedFiles?.[1] === false)) {
        if (!automatic) openModels();
        throw new Error("선택한 모델을 설치한 뒤 다시 전사하세요.");
      }
      let capabilities = hardware;
      function missing(info: Hardware | undefined) {
        if (!info) return undefined;
        if (model.startsWith("cohere") && !info.stt_cpu && !info.stt.length) return "CrispASR";
        if (meeting && diarization === "nemotron" && !info.diar_cpu && !info.diar.length) return "NeMo-Speech.cpp";
      }
      if ((!capabilities || missing(capabilities)) && (model.startsWith("cohere") || (meeting && diarization === "nemotron"))) {
        capabilities = await inspectHardware();
      }
      const engine = missing(capabilities)
        ?? (model.startsWith("cohere") && sttDevice === "cpu" && capabilities && !capabilities.stt_cpu ? "CrispASR CPU" : undefined)
        ?? (meeting && diarization === "nemotron" && diarDevice === "cpu" && capabilities && !capabilities.diar_cpu ? "NeMo-Speech.cpp CPU" : undefined);
      if (engine) {
        if (!automatic) openModels();
        throw new Error(`${engine} 실행을 확인하지 못했습니다. 아래에서 엔진 설치 또는 폴더 선택 후 다시 전사하세요.`);
      }
      const availableStt = capabilities?.stt ?? sttOptions;
      const availableDiar = capabilities?.diar ?? diarOptions;
      const selectedStt = activeDevice(sttDevice, availableStt, availableStt[0] ?? cpu);
      const selectedDiar = activeDevice(diarDevice, availableDiar, availableDiar[0] ?? cpu);
      if ((model.startsWith("cohere") && selectedStt === "cpu" && capabilities && !capabilities.stt_cpu)
        || (meeting && diarization === "nemotron" && selectedDiar === "cpu" && capabilities && !capabilities.diar_cpu)) {
        if (!automatic) openModels();
        throw new Error("선택한 장치에서 엔진이 실행되지 않습니다. 처리 장치를 자동으로 바꾸거나 해당 CPU 엔진을 설치하세요.");
      }
      await invoke("start_job", { job: { audio, markers: file?.markers, receivedIndex, receivedId: row?.id,
        documentId: id, title: file?.title, startIso: file?.date, durationS: file?.duration,
        model, mode: documentMode, diarization, sttDevice: selectedStt, diarDevice: selectedDiar } });
      setOutcomes(previous => {
        const next = { ...previous };
        delete next[id];
        return next;
      });
      setJobKey(id);
      setWorker((before) => ({ ...before, stage: "queued", error: undefined }));
    } catch (error) {
      setOutcomes(previous => ({ ...previous, [id]: { stage: "failed", error: String(error) } }));
      throw error;
    } finally {
      startLock.current = false;
      setStarting(false);
    }
  });

  const scheduling = useRef(false);
  useEffect(() => {
    if ((!batch && (!autoTranscribe || pausedQueue)) || !libraryReady || !localReady || !documentReady ||
        active || downloading || settling || jobKey || scheduling.current) return;
    const queue: TranscriptionTask[] = [
      ...rows.map((row, index) => ({ key: deviceKey(row.mode, row.source_id) || row.id || "", index, date: row.date })),
      ...local.filter(row => row.source_id && !receivedKeys.has(deviceKey(row.mode, row.source_id)))
        .map(file => ({ key: deviceKey(file.mode, file.source_id), file, date: file.date })),
    ].sort((a, b) => a.date.localeCompare(b.date));
    const next = queue.find(task => task.key && !documents.has(task.key) && !attempted.current.has(task.key) && (batch || !outcomes[task.key]));
    if (!next) { if (batch) setBatch(false); return; }
    if (!selectedFiles) return;
    attempted.current.add(next.key);
    scheduling.current = true;
    void start(next.index, next.file, true).finally(() => { scheduling.current = false; });
  });

  function rowTranscribeOptions(key: string, kind: string) {
    return <select aria-label="전사 문서 형식" value={documentModes[key] ?? (kind === "meeting" ? "meeting" : "memo")}
      disabled={active || settling} onChange={event => {
        const mode = event.target.value;
        setDocumentModes(previous => ({ ...previous, [key]: mode }));
      }}>
      <option value="memo">음성 메모</option><option value="meeting">회의</option>
    </select>;
  }

  const saveResult = () => action(async () => {
    const path = await save({ defaultPath: folders ? fileIn(folders.output, `이어들어.${format}`) : `이어들어.${format}`, filters: [{ name: format.toUpperCase(), extensions: [format] }] });
    if (!path) return;
    const withAudio = await invoke<boolean>("save_result", { path, documentId: openedDocument, audioMode });
    setNotice(format !== "html" ? "문서를 저장했습니다." : withAudio
      ? audioMode === "embedded" ? "음성이 포함된 HTML을 저장했습니다." : "HTML과 원본 음성을 저장했습니다. 공유할 때 두 파일을 함께 보내세요."
      : audioMode === "none" ? "음성 없이 HTML을 저장했습니다." : "HTML을 저장했습니다. 원본 음성을 찾지 못했습니다.");
  });

  const showingDocuments = tab === "results";
  const libraryPage = showingDocuments ? "results" : "inbox";
  const pending = deviceRows.filter(row => row.state === "pending").length;
  const canBatch = rows.some(row => !documents.has(deviceKey(row.mode, row.source_id) || row.id || ""))
    || local.some(row => row.source_id && !receivedKeys.has(deviceKey(row.mode, row.source_id)) && !documents.has(deviceKey(row.mode, row.source_id)));
  const usbLabel = usbState === "online" && deviceLink?.kind === "usb" ? `USB 연결됨 · ${deviceLink.port}`
    : usbState === "unresponsive" ? "USB 응답 없음" : usbState === "choose" ? "USB 포트 선택"
    : usbState === "paused" ? "USB 포트 감지됨" : usbState === "checking" ? "USB 확인 중" : "USB 연결 안 됨";
  const hasResults = (key: string) => documents.has(key) && !(jobKey === key && active);
  const matchesFilter = (kind: string) =>
    recordingFilter === "all" || recordingFilter === (kind === "meeting" ? "meeting" : "personal");
  const visibleReceived = rows.map((row, index) => ({
    row, index, key: deviceKey(row.mode, row.source_id) || row.id || "",
  })).filter(({ row, key }) => matchesFilter(row.mode) && (!showingDocuments || hasResults(key)));
  const visibleLocal = local.map(row => ({ row, key: deviceKey(row.mode, row.source_id) || row.path }))
    .filter(({ row, key }) => !receivedKeys.has(deviceKey(row.mode, row.source_id)) &&
      matchesFilter(row.mode) && (!showingDocuments || hasResults(key)));
  const visibleDevice = showingDocuments ? [] : deviceRows.filter(row => {
    const key = deviceKey(row.mode, row.id);
    return !receivedKeys.has(key) && !copies.has(key) && matchesFilter(row.mode);
  });
  const hasVisibleRows = visibleReceived.length + visibleLocal.length + visibleDevice.length > 0;

  return <Tabs value={tab === "report" ? "results" : tab} onValueChange={setTab} className="app-shell gap-0">
    <aside className="app-sidebar">
      <div className="app-brand"><img src={recorderIcon} alt="" />이어들어 녹음기</div>
      <TabsList aria-label="주 메뉴" className="app-nav">
        <TabsTrigger value="inbox">녹음</TabsTrigger>
        <TabsTrigger value="results" onClick={() => { if (tab === "report") setTab("results"); }}>전사 결과</TabsTrigger>
        <TabsTrigger value="device">녹음기 관리</TabsTrigger>
        <TabsTrigger value="settings">앱 설정</TabsTrigger>
      </TabsList>
      <div className="app-links">
        <Button variant="ghost" size="sm" onClick={() => void action(() => invoke("open_help", { page: "guide" }))}>이용 안내</Button>
        <Button variant="ghost" size="sm" onClick={() => void action(() => invoke("open_help", { page: "releases" }))}>릴리즈</Button>
        <Button variant="ghost" size="sm" onClick={() => void action(() => invoke("open_help", { page: "repository" }))}>GitHub</Button>
      </div>
    </aside>
    <main className="app-main">
      <header className="app-topbar">
        <span>{active ? labels[worker.stage] ?? "녹음 처리 중" : importing ? "녹음을 가져오는 중" : downloading ? "모델 다운로드 중" : ""}</span>
        <button type="button" className="usb-indicator" data-connected={usbState === "online"} onClick={openRecorderSettings}>
          <span className="usb-light" aria-hidden="true" /><span aria-live="polite">{usbLabel}</span>
        </button>
      </header>
      <div className="app-workspace space-y-4">
      <div role="status" aria-live="polite">{notice || worker.error ? <p className="rounded-lg border bg-card p-3 text-sm">{notice || worker.error}</p> : null}</div>
      {(tab === "inbox" || showingDocuments) && <TabsContent value={libraryPage} className="space-y-4">
        <div className="page-heading">
          <div><h1>{showingDocuments ? "전사 결과" : "녹음 목록"}</h1>
          <p>{showingDocuments ? "전사한 음성 메모와 회의록을 열고 편집하거나 내보냅니다." : "녹음기에서 가져오거나, PC에서 음성 파일을 열어 전사하세요."}</p></div>
          {!showingDocuments && <div className="flex flex-wrap items-center gap-2">
            <select aria-label="가져올 파일의 녹음 구분" value={mode} onChange={event => setMode(event.target.value)}>
              <option value="memo">음성 메모로 열기</option><option value="meeting">회의로 열기</option>
            </select>
            <Button onClick={() => void browseAudio()}>음성 파일 열기</Button>
          </div>}
        </div>
        <Card className="library-card">
          <CardContent className="flex flex-wrap items-center gap-2">
            <label className="flex items-center gap-2 text-sm">구분
              <select value={recordingFilter} onChange={event => setRecordingFilter(event.target.value)}>
                <option value="all">전체</option><option value="personal">음성 메모</option><option value="meeting">회의</option>
              </select>
            </label>
            {!showingDocuments && <>
            <Button size="sm" variant="outline" onClick={() => {
              failedImport.current.clear();
              failedCleanup.current.clear();
              if (deviceLink) void syncDevice(deviceLink);
              else if (usbPort || ports.length === 1) void syncDevice({ kind: "usb", port: usbPort || ports[0] });
              if (inbox) void readInbox(inbox);
            }}>새로고침</Button>
            <Button size="sm" variant="outline" disabled={!canBatch || batch || active || downloading || settling || !documentReady}
              onClick={() => { attempted.current.clear(); setPausedQueue(false); setBatch(true); }}>대기 녹음 모두 전사</Button>
            {(active || batch) && <Button size="sm" variant="outline" onClick={() => {
              setBatch(false);
              setPausedQueue(true);
              if (active) void action(() => invoke("cancel", { download: false }));
            }}>전사 취소</Button>}
            {inboxNotice && <p role="status" className="w-full text-sm text-muted-foreground">{inboxNotice}</p>}
            </>}
          </CardContent>
          {hasVisibleRows ? <CardContent className="overflow-x-auto"><table className="recordings-table w-full text-left text-sm">
            <thead className="text-muted-foreground"><tr><th scope="col">녹음</th><th scope="col">구분</th><th scope="col">길이</th><th scope="col">상태</th><th scope="col"><span className="sr-only">작업</span></th></tr></thead>
            <tbody>{visibleReceived.map(({ row, index, key }) => <tr key={row.id ?? index} className="border-t [&>td]:py-2 [&>td]:pr-3">
              <td><div className="font-medium">{recordingTitle(row.title, row.date, row.mode)}</div><span className="text-xs text-muted-foreground">{row.date.replace("T", " ")}</span></td><td>{row.mode === "meeting" ? "회의" : "음성 메모"}</td><td>{time(row.duration)}</td>
              <td><Badge variant={hasResults(key) ? "secondary" : "outline"}>{hasResults(key) ? "전사 완료" : "PC 수신 완료"}</Badge>{!showingDocuments && statusText(row.mode, row.source_id) && <div className="text-xs text-muted-foreground">{statusText(row.mode, row.source_id)}</div>}
                {outcomes[key] && <p className="text-xs break-words text-destructive">{outcomes[key].error || labels[outcomes[key].stage]}</p>}</td>
              <td className="row-actions">{hasResults(key) ? <Button size="sm" variant="outline" onClick={() => void openDocument(key)}>결과 보기</Button>
                : <Button size="sm" variant="outline" disabled={active || downloading || settling || !!jobKey} onClick={() => void start(index)}>{jobKey === key && active ? labels[worker.stage] : "전사 시작"}</Button>}
                {!hasResults(key) && rowTranscribeOptions(key, row.mode)}
                {row.id && (renaming?.id === row.id && renaming ? <form className="inline-flex flex-wrap gap-1" onSubmit={event => {
                  event.preventDefault(); void manageReceived(row, renaming.title.trim());
                }}>
                  <input className="w-40 rounded-md border px-2" aria-label="PC 표시 이름" value={renaming.title} maxLength={160}
                    onChange={event => setRenaming({ id: renaming.id, title: event.target.value })} />
                  <Button type="submit" size="sm" disabled={active}>저장</Button>
                  <Button type="button" size="sm" variant="outline" onClick={() => setRenaming(undefined)}>취소</Button>
                </form> : !showingDocuments && <RecordingMenu disabled={active} rename={() => setRenaming({ id: row.id!, title: row.title ?? "" })}
                  remove={() => void manageReceived(row, null)} removeLabel="PC에서 삭제" />)}
              </td>
            </tr>)}
            {visibleLocal.map(({ row, key }) => <tr key={row.path} className="border-t [&>td]:py-2 [&>td]:pr-3">
                <td><div className="font-medium">{recordingTitle(row.title, row.date, row.mode)}</div>{row.date && <span className="text-xs text-muted-foreground">{row.date.replace("T", " ")}</span>}
                  {row.markers_truncated && <p className="text-xs text-muted-foreground">USB 가져오기에서는 처음 64개 마커가 표시됩니다.</p>}</td><td>{row.mode === "meeting" ? "회의" : "음성 메모"}</td>
                <td>{row.duration ? time(row.duration) : "—"}</td><td><Badge variant={hasResults(key) ? "secondary" : "outline"}>{hasResults(key) ? "전사 완료" : row.source_id ? "PC에 복사됨" : "PC 파일"}</Badge>{!showingDocuments && statusText(row.mode, row.source_id) && <div className="text-xs text-muted-foreground">{statusText(row.mode, row.source_id)}</div>}
                  {outcomes[key] && <p className="text-xs break-words text-destructive">{outcomes[key].error || labels[outcomes[key].stage]}</p>}</td>
                <td className="row-actions">{hasResults(key) ? <Button size="sm" variant="outline" onClick={() => void openDocument(key)}>결과 보기</Button>
                  : <Button size="sm" variant="outline" disabled={active || downloading || settling || !!jobKey} onClick={() => void start(undefined, row)}>{jobKey === key && active ? labels[worker.stage] : "전사 시작"}</Button>}
                  {!hasResults(key) && rowTranscribeOptions(key, row.mode)}
                  {renaming?.id === row.path ? <form className="inline-flex flex-wrap gap-1" onSubmit={event => {
                    event.preventDefault(); void manageLocal(row, renaming.title.trim());
                  }}>
                    <input className="w-40 rounded-md border px-2" aria-label="PC 표시 이름" value={renaming.title} maxLength={160}
                      onChange={event => setRenaming({ id: row.path, title: event.target.value })} />
                    <Button type="submit" size="sm" disabled={active}>저장</Button>
                    <Button type="button" size="sm" variant="outline" onClick={() => setRenaming(undefined)}>취소</Button>
                  </form> : !showingDocuments && <RecordingMenu disabled={active} rename={() => setRenaming({ id: row.path, title: row.title })}
                    remove={() => void manageLocal(row, null)} removeLabel={row.source_id ? "PC에서 삭제" : "목록에서 빼기"} />}
                </td>
              </tr>)}
            {visibleDevice.map(row => <tr key={row.path} className="border-t [&>td]:py-2 [&>td]:pr-3">
              <td><div className="font-medium">{recordingTitle(row.title, row.date, row.mode)}</div><span className="text-xs text-muted-foreground">{row.date.replace("T", " ")}</span></td><td>{row.mode === "meeting" ? "회의" : "음성 메모"}</td>
              <td>{time(row.duration)}</td><td><Badge variant="outline">{importing === deviceKey(row.mode, row.id) ? "PC로 가져오는 중" : row.state === "sent" ? "서버 전송 완료" : row.state === "conflict" ? "서버 전송 충돌" : "전송 대기"}</Badge></td>
              <td><Button size="sm" variant="outline" disabled={!!importing || !deviceLink} onClick={() => deviceLink && void importRecording(row, deviceLink)}>PC로 가져오기</Button></td>
            </tr>)}</tbody>
          </table></CardContent> : <CardContent className="text-sm text-muted-foreground">
            {showingDocuments ? "표시할 전사 결과가 없습니다. 녹음 메뉴에서 전사를 시작할 수 있습니다." : "조건에 맞는 녹음이 없습니다."}
          </CardContent>}
        </Card>
      </TabsContent>}
      {tab === "report" && <TabsContent value="results" className="space-y-4">
        <div className="page-heading"><div className="flex flex-wrap items-center gap-3">
          <Button variant="outline" onClick={() => setTab(reportBack)}>{reportBack === "inbox" ? "녹음 목록" : "전사 결과 목록"}</Button>
          <h1>결과 보기</h1>
          <Help label="저장 형식 안내">공유용은 HTML, 문서 편집용은 Markdown, 표 작업에는 CSV를 선택하세요.</Help></div></div>
        {reportUrl && <>
            <div className="flex flex-wrap items-center gap-2">
              <select aria-label="저장 형식" value={format} onChange={(e) => setFormat(e.target.value)}>{["html", "md", "txt", "csv", "json"].map((x) => <option key={x} value={x}>{x.toUpperCase()}</option>)}</select>
              {format === "html" && <select aria-label="HTML에 음성 저장" value={audioMode} onChange={event => setAudioMode(event.target.value)}>
                <option value="embedded">HTML에 음성 포함</option>
                <option value="separate">음성을 별도 파일로 저장</option>
                <option value="none">음성 제외</option>
              </select>}
              <Button onClick={() => void saveResult()}>문서 내보내기</Button>
              <Button variant="outline" disabled={summarizing} onClick={() => void action(async () => {
                const { destination } = await invoke<{ destination?: string }>("summary_settings", { provider: null });
                if (!destination) { setSection("storage"); setTab("settings"); throw new Error("먼저 AI 요약 서버를 설정하세요."); }
                if (!window.confirm(`전사 내용을 ${destination}에 보내 요약하시겠습니까?`)) return;
                setSummarizing(true);
                try {
                  await invoke("summarize_result", { destination, documentId: openedDocument });
                  setReportVersion(version => version + 1);
                }
                finally { setSummarizing(false); }
              })}>{summarizing ? "요약 중…" : "AI 요약"}</Button>
            </div>
            <iframe ref={reportFrame} key={reportVersion} title="전사 결과 문서" src={reportUrl} sandbox="allow-scripts allow-downloads" allow="clipboard-write *"
              className="block h-[calc(100vh-15rem)] min-h-[28rem] w-full rounded-xl border bg-card" />
        </>}
      </TabsContent>}
      <TabsContent value="device" className="space-y-4">
        <div className="page-heading"><div><h1>녹음기 관리</h1><p>연결 상태를 확인하고 녹음기 설정, SD 카드, 펌웨어를 관리합니다.</p></div></div>
        <Tabs value={deviceSection} onValueChange={setDeviceSection} className="gap-4">
          <TabsList aria-label="녹음기 관리 메뉴" className="subnav"><TabsTrigger value="connection">연결·가져오기</TabsTrigger><TabsTrigger value="configure">기기 설정</TabsTrigger><TabsTrigger value="sd">SD 카드</TabsTrigger><TabsTrigger value="firmware">펌웨어</TabsTrigger></TabsList>
          <TabsContent value="connection" className="space-y-4">
        <Card><CardHeader><CardTitle>USB로 녹음 가져오기</CardTitle><CardDescription>{usbLabel}{pending > 0 && ` · ${usbOnly ? "PC로 가져오기 대기" : "기기에서 서버로 전송 대기"} ${pending}건`}</CardDescription></CardHeader>
        <CardContent className="space-y-3">
        {ports.length > 1 && <select aria-label="녹음기 USB 포트" value={usbPort} onChange={event => setUsbPort(event.target.value)}>
          <option value="">USB 포트 선택</option>{ports.map(port => <option key={port}>{port}</option>)}
        </select>}
        {syncMessage && <p role="status" className="text-sm text-muted-foreground">{syncMessage}</p>}
        <div className="flex flex-wrap items-center gap-3">
          <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={autoImport} onChange={event => {
            setAutoImport(event.target.checked);
            localStorage.setItem("eardrop.autoImport", event.target.checked ? "on" : "off");
          }} />USB 연결 시 새 녹음 자동 가져오기</label>
          <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={removeAfterCopy} disabled={usbOnly} onChange={event => {
            setRemoveAfterCopy(event.target.checked);
            localStorage.setItem("eardrop.removeAfterCopy", event.target.checked ? "on" : "off");
          }} />서버 전송 완료 원본 자동 삭제</label>
          <Help label="원본 자동 삭제 조건">USB 연결 중 PC 복사본의 크기와 녹음 ID를 확인한 뒤, 기기가 서버 전송 완료로 표시한 원본을 지웁니다. 앞서 가져온 녹음에도 적용됩니다.</Help>
          <Button variant="outline" size="sm" onClick={async () => { setUsbPort(""); await syncDevice({ kind: "wifi" }); setTab("inbox"); }}>Wi-Fi 직접 연결 목록 읽기</Button>
          <Help label="Wi-Fi 직접 연결 도움말">USB를 분리하고 녹음기의 BOOT와 PWR을 함께 눌러 설정 화면을 엽니다. PC를 녹음기의 EARDROP Wi-Fi에 연결한 뒤 목록을 읽으세요.</Help>
        </div>
        </CardContent></Card>
        <Card>
          <CardHeader><CardTitle>Wi-Fi 녹음 수신</CardTitle>
            <CardDescription>{inbox ? "수신 목록을 열었습니다. 현재 기기 연결 여부는 수신기에서 확인하세요." : "수신 폴더가 아직 준비되지 않았습니다."}</CardDescription>
          </CardHeader>
          <CardContent className="space-y-3">
            {folders && <div><p className="text-sm font-medium">수신 폴더</p><p className="break-all text-sm text-muted-foreground">{inbox || folders.recordings}</p></div>}
            <WifiReceiver onStarted={() => { if (folders) void readInbox(folders.recordings); }} />
            <Button variant="outline" onClick={() => void chooseInbox()}>수신 폴더 선택</Button>
            {inboxNotice && <p role="status" className="text-sm">{inboxNotice}</p>}
          </CardContent>
        </Card>
          </TabsContent>
          <TabsContent value="configure"><DeviceManagement /></TabsContent>
          <TabsContent value="sd"><DeviceFiles receivedIds={new Set(rows.flatMap(row => row.source_id ? [row.source_id] : []))} /></TabsContent>
          <TabsContent value="firmware"><Card><CardHeader><CardTitle>USB 펌웨어 백업과 설치</CardTitle></CardHeader>
            <CardContent><Firmware folder={folders?.firmware} /></CardContent></Card></TabsContent>
        </Tabs>
      </TabsContent>
      <TabsContent value="settings" className="space-y-4">
        <div className="page-heading"><div><h1>앱 설정</h1><p>전사 모델과 결과 저장 방법을 설정합니다.</p></div></div>
        <Tabs value={section} onValueChange={setSection} className="gap-4">
          <TabsList aria-label="앱 설정 메뉴" className="subnav"><TabsTrigger value="processing">전사·화자 구분</TabsTrigger><TabsTrigger value="storage">저장·AI 요약</TabsTrigger></TabsList>
          <TabsContent value="processing" className="space-y-4">
        <Card><CardHeader><CardTitle className="flex items-center gap-2">전사와 회의 화자 구분 <Help label="화자 구분 도움말">화자 구분 모델은 회의 녹음에만 적용합니다.</Help></CardTitle></CardHeader>
          <CardContent className="space-y-4">
          <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={autoTranscribe} onChange={event => {
            setAutoTranscribe(event.target.checked);
            setPausedQueue(false);
            localStorage.setItem("eardrop.autoTranscribe", event.target.checked ? "on" : "off");
          }} />받은 녹음 자동 전사</label>
            <div className="grid gap-3 sm:grid-cols-2">
              <label className="grid gap-1 text-sm">전사 모델<select value={model} onChange={(e) => setModel(e.target.value as ModelId)}>{Object.entries(models).map(([id, name]) => <option key={id} value={id}>{name}{id === recommendedModel ? " · 권장" : ""}{sizeHint(id)}</option>)}</select>
                {selectedFiles && <span className="text-muted-foreground">{selectedFiles[0] ? "모델 파일 있음" : "모델 파일 설치 필요"}</span>}
              </label>
              <label className="grid gap-1 text-sm">회의 화자 구분<select value={diarization} onChange={(e) => setDiarization(e.target.value)}><option value="none">사용 안 함</option><option value="nemotron">Nemotron · 권장{sizeHint("nemotron")}</option><option value="sherpa-3dspeaker">sherpa-onnx + 3D-Speaker{sizeHint("sherpa")}</option></select>
                {selectedFiles && diarId !== "none" && <span className="text-muted-foreground">{selectedFiles[1] ? "모델 파일 있음" : "모델 파일 설치 필요"}</span>}
              </label>
            </div>
            <section className="space-y-2 rounded-lg border p-3 text-sm">
              <div className="flex flex-wrap items-center gap-2">
                <h3 className="font-medium">실행 엔진</h3>
                <Help label="실행 엔진 도움말">Cohere는 CrispASR, Nemotron은 NeMo-Speech.cpp가 필요합니다. Whisper CPU는 앱에 포함돼 있습니다.</Help>
                <Button variant="outline" size="sm" onClick={() => void action(chooseEngines)} disabled={!!installingEngine || active}>엔진 폴더 선택</Button>
                <Button variant="outline" size="sm" onClick={() => void inspectHardware()} disabled={detecting || !!installingEngine}>{detecting ? "확인 중…" : "엔진 다시 확인"}</Button>
                <Button variant="outline" size="sm" onClick={() => void action(() => invoke("open_help", { page: "engines" }))}>엔진 설치 안내</Button>
              </div>
              {engineFolder && <p className="break-all text-muted-foreground">{engineFolder}</p>}
              {hardware && [{ title:"CrispASR", id:"crispasr", good:hardware.stt_cpu, error:hardware.stt_cpu_error, path:hardware.stt_cpu_path },
                { title:"NeMo-Speech.cpp", id:"nemo-speech", good:hardware.diar_cpu, error:hardware.diar_cpu_error, path:hardware.diar_cpu_path }].map(engine =>
                <div key={engine.id} className="flex flex-wrap items-center gap-2">
                  <span className="font-medium">{engine.title} CPU</span>
                  <Badge variant="outline">{engine.good ? "실행 확인됨" : engine.error || "실행 확인 필요"}</Badge>
                  {!engine.good && navigator.userAgent.includes("Windows") && <Button variant="outline" size="sm"
                    disabled={!!installingEngine || active || detecting} onClick={() => void installEngine(engine.id)}>
                    {installingEngine === engine.id ? "설치 중…" : `${engine.title} CPU 설치`}
                  </Button>}
                  {!engine.good && engine.path && <span className="basis-full break-all text-muted-foreground">확인한 경로 {engine.path}</span>}
                </div>)}
            </section>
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
          </TabsContent>
          <TabsContent value="storage" className="space-y-4">
        <FolderSettings folders={folders} onChange={(value) => {
          setFolders(value);
          setInbox(undefined);
          setRows([]);
        }} />
        <label className="flex items-center gap-2 rounded-xl border bg-card p-4 text-sm">
          <input type="checkbox" checked={autoExport} onChange={event => {
            setAutoExport(event.target.checked);
            localStorage.setItem("eardrop.autoExport", event.target.checked ? "on" : "off");
          }} />전사 후 결과 폴더에 HTML·Markdown·CSV·원본 JSON 저장
        </label>
        <SummarySettings />
          </TabsContent>
        </Tabs>
      </TabsContent>
      </div>
    </main>
  </Tabs>;
}

createRoot(document.getElementById("root")!).render(<App />);
