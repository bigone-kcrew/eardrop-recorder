import { invoke, isTauri } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";

type Status = { running: boolean; error?: string };
type Pairing = { url: string; pin: string; device_id: string; personal_token: string; meeting_token: string };

export function WifiReceiver({ onStarted }: { onStarted: () => void }) {
  const [address, setAddress] = useState(() => localStorage.getItem("eardrop.receiveAddress") || "");
  const [running, setRunning] = useState(false);
  const [busy, setBusy] = useState(false);
  const [message, setMessage] = useState("");
  const [devices, setDevices] = useState<string[]>();
  const [pair, setPair] = useState<Pairing>();

  useEffect(() => {
    if (!isTauri()) return;
    let current = true;
    const refresh = () => void invoke<Status>("wifi_receiver_status").then(status => {
      if (!current) return;
      setRunning(status.running);
      if (status.error) setMessage(status.error);
    }).catch(error => { if (current) setMessage(String(error)); });
    refresh();
    const timer = setInterval(refresh, 1500);
    return () => { current = false; clearInterval(timer); };
  }, []);

  async function run(action: string) {
    setBusy(true);
    setMessage("");
    try {
      if (action === "stop_wifi_receiver") {
        await invoke(action);
        setMessage("수신기 종료를 요청했습니다.");
        return;
      }
      const value = address.trim();
      if (action === "create_wifi_pairing") {
        setPair(await invoke<Pairing>(action, { address: value }));
        setMessage("등록값을 만들었습니다. 녹음기 설정에 저장한 뒤 이 화면에서 닫으세요.");
      } else {
        await invoke(action, { address: value });
        if (action === "start_wifi_receiver") {
          setRunning(true);
          onStarted();
        }
        setMessage(action === "start_wifi_receiver" ? "수신기 시작을 요청했습니다." : "수신 폴더를 준비했습니다. 기기를 등록하세요.");
      }
      localStorage.setItem("eardrop.receiveAddress", value);
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }

  async function listDevices(revoke?: string) {
    setBusy(true);
    setMessage("");
    try {
      if (revoke) {
        if (!window.confirm("이 녹음기의 수신 토큰 두 개를 폐기할까요?")) return;
        await invoke("revoke_wifi_device", { device: revoke });
        if (pair?.device_id === revoke) setPair(undefined);
      }
      setDevices(await invoke<string[]>("wifi_receiver_devices"));
    } catch (error) { setMessage(String(error)); }
    finally { setBusy(false); }
  }

  return <div className="space-y-2">
    <p className="text-sm">앱에서 실행한 수신기 · {running ? "실행 중" : "중지됨"}</p>
    <label className="grid max-w-sm gap-1 text-sm">이 PC의 수신 주소
      <input type="text" value={address} placeholder="192.168.1.20:8766" onChange={event => { setAddress(event.target.value); setPair(undefined); }} disabled={busy || running} />
    </label>
    <div className="flex flex-wrap gap-2">
      <Button type="button" variant="outline" disabled={busy || running} onClick={() => void run("initialize_wifi_receiver")}>수신 폴더 준비</Button>
      <Button type="button" variant="outline" disabled={busy || running} onClick={() => void run("create_wifi_pairing")}>기기 등록값 만들기</Button>
      <Button type="button" variant="outline" disabled={busy || running} onClick={() => void listDevices()}>등록 기기 보기</Button>
      <Button type="button" disabled={busy} onClick={() => void run(running ? "stop_wifi_receiver" : "start_wifi_receiver")}>{running ? "수신 중지" : "수신 시작"}</Button>
    </div>
    {devices && <ul className="space-y-1 text-sm">{devices.length === 0 && <li>등록된 녹음기가 없습니다.</li>}
      {devices.map(device => <li className="flex flex-wrap items-center gap-2 break-all" key={device}>
        <code>{device}</code><Button type="button" size="sm" variant="outline" disabled={busy || running}
          onClick={() => void listDevices(device)}>등록 폐기</Button>
      </li>)}
    </ul>}
    {pair && <div className="space-y-2 rounded border p-3">
      <p className="text-sm">단일 서버는 음성 메모 토큰을 사용하세요. 두 서버 방식은 용도별 토큰을 입력하세요.</p>
      <textarea className="w-full break-all rounded border p-2 text-sm" aria-label="기기 등록값" rows={6} readOnly
        value={`주소 ${pair.url}\n인증서 SHA-256 ${pair.pin}\n기기 ID ${pair.device_id}\n음성 메모 토큰 ${pair.personal_token}\n회의 토큰 ${pair.meeting_token}`} />
      <Button type="button" size="sm" variant="outline" onClick={() => setPair(undefined)}>등록값 닫기</Button>
    </div>}
    {message && <p role="status" className="break-words text-sm">{message}</p>}
  </div>;
}
