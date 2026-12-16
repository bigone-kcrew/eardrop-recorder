import { invoke, isTauri } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";

type Devices = { ports: string[]; image: string | null };
type Progress = { operation: "backup" | "install" | null; state: string; step: string; backupFile: string | null };

export function Firmware({ folder: firmwareFolder }: { folder?: string }) {
  const [ports, setPorts] = useState<string[]>([]);
  const [port, setPort] = useState("");
  const [image, setImage] = useState("");
  const [progress, setProgress] = useState<Progress>();
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const running = busy || progress?.state === "running";
  const job = progress?.operation === "backup" ? "백업" : "설치";

  const refresh = useCallback(async () => {
    if (!isTauri()) return;
    setMessage("");
    try {
      const value = await invoke<Devices>("firmware_devices");
      setPorts(value.ports);
      setPort((current) => value.ports.includes(current) ? current : value.ports.length === 1 ? value.ports[0] : "");
      setImage((current) => current || value.image || "");
    } catch (error) { setMessage(String(error)); }
  }, []);

  useEffect(() => {
    if (!isTauri()) return;
    let current = true;
    let polling = false;
    const poll = async () => {
      if (polling) return;
      polling = true;
      try {
        const next = await invoke<Progress>("firmware_progress");
        if (current) setProgress(next);
      } catch (error) {
        if (current) setMessage(String(error));
      } finally { polling = false; }
    };
    void refresh();
    void poll();
    const timer = setInterval(() => void poll(), 400);
    return () => { current = false; clearInterval(timer); };
  }, [refresh]);

  async function run(kind: "backup" | "install") {
    setBusy(true);
    setMessage("");
    try {
      if (kind === "install" && !window.confirm(`${port} 기기의 펌웨어를 교체합니다. 지금 설치할까요?`)) return;
      const folder = kind === "backup" ? await open({ title: "백업 보관 폴더", directory: true, defaultPath: firmwareFolder }) : null;
      if (kind === "backup" && typeof folder !== "string") return;
      await invoke("start_firmware", { port, operation: kind === "backup" ? { kind, folder } : { kind, image } });
      setProgress(await invoke<Progress>("firmware_progress"));
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }

  return <Card>
    <CardHeader><CardTitle>USB 펌웨어</CardTitle><CardDescription>Waveshare ESP32-S3-ePaper-1.54G (8MB) 처음 설치 또는 업데이트</CardDescription></CardHeader>
    <CardContent className="space-y-4">
      <ol className="list-decimal space-y-1 pl-5 text-sm">
        <li>기기를 끄고 FAT32 microSD 카드를 넣으세요. 기존 카드를 쓴다면 녹음과 설정을 PC에 먼저 복사하세요.</li>
        <li><strong>BOOT 버튼을 누른 채</strong> 데이터 전송용 USB 케이블을 연결한 뒤 버튼을 놓으세요.</li>
        <li><strong>포트 새로고침</strong>을 누르고 녹음기의 COM 포트와 설치 이미지를 확인하세요.</li>
      </ol>
      <div className="flex flex-wrap items-end gap-2">
        <label className="grid gap-1 text-sm">COM 포트
          <select value={port} onChange={(event) => setPort(event.target.value)} disabled={running}>
            <option value="">{ports.length ? "포트 선택" : "감지된 포트 없음"}</option>
            {ports.map((id) => <option key={id} value={id}>{id}</option>)}
          </select>
        </label>
        <Button variant="outline" disabled={running} onClick={() => void refresh()}>포트 새로고침</Button>
      </div>
      <div className="flex flex-wrap items-center gap-2 border-t pt-4">
        <span className="break-all text-sm">{image.split(/[\\/]/).pop() || "펌웨어 이미지 선택 필요"}</span>
        <Button variant="outline" disabled={running} onClick={async () => {
          try {
            const file = await open({ title: "펌웨어 이미지 선택", defaultPath: firmwareFolder, filters: [{ name: "펌웨어", extensions: ["bin"] }] });
            if (typeof file === "string") setImage(file);
          } catch (error) { setMessage(String(error)); }
        }}>이미지 선택</Button>
      </div>
      <p className="text-sm text-muted-foreground">이전 펌웨어로 돌아갈 수 있도록 먼저 백업해 두세요. 설치를 검증하면 카드가 들어 있는 상태에서 일반 부팅으로 재시작을 요청합니다. USB 작업 도구 다운로드에 인터넷이 필요합니다.</p>
      <div className="flex flex-wrap gap-2">
        <Button variant="outline" disabled={!port || running} onClick={() => void run("backup")}>백업</Button>
        <Button disabled={!port || !image || running} onClick={() => void run("install")}>설치</Button>
      </div>
      <div role="status" aria-live="polite" className="space-y-1 rounded-lg border bg-muted p-3 text-sm">
        <p className="font-semibold">{progress?.state === "running" ? `${job} 진행 중` : progress?.state === "complete" ? `${job} 완료` : progress?.state === "failed" ? `${job} 실패` : "USB 작업 대기 중"}</p>
        {progress?.step && <p className="whitespace-pre-wrap break-words">{progress.step}</p>}
        {progress?.backupFile && <p className="break-all">백업 파일 {progress.backupFile}</p>}
        {running && <p>작업이 끝날 때까지 USB를 분리하지 마세요.</p>}
        {message && <p>{message}</p>}
      </div>
    </CardContent>
  </Card>;
}
