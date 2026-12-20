import { Help } from "./help";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { useCallback, useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { Card, CardContent, CardDescription, CardHeader, CardTitle } from "@/components/ui/card";

type Target = { url: string; token?: string; pin?: string };

function Server({ name }: { name: string }) {
  return <fieldset className="grid gap-2 rounded-lg border p-3">
    <legend className="px-1 text-sm font-medium">{name === "meeting" ? "회의 서버" : "기본 서버"}</legend>
    <label className="grid gap-1 text-sm">서버 주소<input name={`${name}-url`} type="url" placeholder="https://…" /></label>
    <label className="grid gap-1 text-sm">토큰<input name={`${name}-token`} type="password" autoComplete="off" /></label>
    <label className="grid gap-1 text-sm">인증서 SHA-256 지문<input name={`${name}-pin`} autoComplete="off" /></label>
  </fieldset>;
}

export function DeviceManagement() {
  const windows = navigator.userAgent.includes("Windows");
  const [port, setPort] = useState("");
  const [ports, setPorts] = useState<string[]>([]);
  const [loadingPorts, setLoadingPorts] = useState(false);
  const [mode, setMode] = useState("");
  const [running, setRunning] = useState(false);
  const [message, setMessage] = useState("");
  const loadPorts = useCallback(async () => {
    if (!windows || !isTauri()) return;
    setLoadingPorts(true);
    setMessage("");
    try {
      const { ports: detected } = await invoke<{ ports: string[] }>("firmware_devices");
      setPorts(detected);
      setPort((current) => detected.includes(current) ? current : detected.length === 1 ? detected[0] : "");
    } catch {
      setPorts([]);
      setPort("");
      setMessage("USB 포트 목록을 읽지 못했습니다. 녹음기를 연결하고 다시 새로고침하세요.");
    } finally {
      setLoadingPorts(false);
    }
  }, [windows]);
  useEffect(() => { void loadPorts(); }, [loadPorts]);
  return <Card><CardHeader><CardTitle>USB 기기 관리</CardTitle>
    <CardDescription>대기 중인 녹음기를 USB로 연결하고 적용을 누르세요. 녹음기에 ‘PC 설정’이 뜨면 BOOT를 눌러 승인하세요.</CardDescription>
  </CardHeader><CardContent>
    <form className="space-y-4" onSubmit={async (event) => {
      event.preventDefault();
      if (!port.trim() || loadingPorts || running) return;
      const form = event.currentTarget;
      const data = new FormData(form);
      const field = (name: string) => String(data.get(name) || "");
      const settings: Record<string, unknown> = {};
      if (mode) {
        settings.usb_only = mode === "pc";
        if (mode !== "pc") settings.dual_server_buttons = mode === "dual";
      }
      if (field("ssid")) settings.wifi = [{ ssid: field("ssid"), pass: field("password") }];
      if (field("sampleRate")) settings.sample_rate = Number(field("sampleRate"));
      if (field("gain")) settings.mic_gain_db = Number(field("gain"));
      if (field("agc")) settings.agc = field("agc") === "on";
      for (const name of ["personal", "meeting"]) {
        if (!field(`${name}-url`)) continue;
        const target: Target = { url: field(`${name}-url`).trim() };
        if (field(`${name}-token`)) target.token = field(`${name}-token`);
        if (field(`${name}-pin`)) target.pin = field(`${name}-pin`).trim();
        settings[name] = target;
      }
      setRunning(true);
      setMessage(windows ? "녹음기에 PC 설정 요청이 뜨면 BOOT를 눌러 승인하세요." : "녹음기의 USB 설정 응답을 기다리는 중입니다.");
      try {
        const restart = await invoke<boolean>("configure_device", {
          port: port.trim(), synchronize: data.has("sync"),
          settings: Object.keys(settings).length ? settings : null,
        });
        setMessage(restart ? "설정을 저장했습니다. 녹음기가 재시작합니다." : "녹음기 시각을 동기화했습니다.");
        form.reset();
        setMode("");
      } catch (error) { setMessage(String(error)); }
      finally { setRunning(false); }
    }}>
      <div className="grid gap-3 sm:grid-cols-2">
        {windows ? <div className="flex flex-wrap items-end gap-2">
          <label className="grid gap-1 text-sm">COM 포트
            <select required value={port} onChange={(event) => setPort(event.target.value)} disabled={running || loadingPorts}>
              <option value="">{loadingPorts ? "포트 확인 중…" : ports.length ? "포트 선택" : "감지된 포트 없음"}</option>
              {ports.map((name) => <option key={name} value={name}>{name}</option>)}
            </select>
          </label>
          <Button type="button" variant="outline" disabled={running || loadingPorts} onClick={() => void loadPorts()}>포트 새로고침</Button>
        </div> : <label className="grid gap-1 text-sm">USB 포트
          <input required value={port} onChange={(event) => setPort(event.target.value)} placeholder="/dev/ttyACM0" disabled={running} />
        </label>}
        <label className="grid gap-1 text-sm">전송 대상<select value={mode} onChange={(event) => setMode(event.target.value)}>
          <option value="">기존 설정 유지</option><option value="pc">PC 단독 (USB)</option><option value="single">서버 1개 + USB 복사 가능</option><option value="dual">서버 2개 + USB 복사 가능</option>
        </select></label>
      </div>
      <label className="flex items-center gap-2 text-sm"><input type="checkbox" name="sync" defaultChecked /> PC 시각으로 동기화 (한국 표준시)</label>
      <div className="grid gap-3 sm:grid-cols-2">
        <label className="grid gap-1 text-sm">Wi-Fi SSID<input name="ssid" autoComplete="off" /></label>
        <label className="grid gap-1 text-sm">Wi-Fi 비밀번호<input name="password" type="password" autoComplete="off" /></label>
      </div>
      <p className="text-sm text-muted-foreground">SSID를 입력하면 기기의 Wi-Fi 목록을 이 네트워크로 바꿉니다. 비워두면 기존 목록을 유지합니다.</p>
      {mode === "pc" && <p className="text-sm text-muted-foreground">서버 전송을 멈춥니다. USB로 PC에 저장한 녹음의 SD 원본은 자동으로 삭제됩니다.</p>}
      <details><summary className="cursor-pointer text-sm font-medium">서버와 녹음 설정</summary>
        <p className="my-2 text-sm text-muted-foreground">변경할 서버의 주소를 입력하세요. 비밀번호나 토큰은 기기로 직접 보냅니다.</p>
        {mode !== "pc" && <div className="grid gap-3 sm:grid-cols-2"><Server name="personal" />{mode !== "single" && <Server name="meeting" />}</div>}
        <div className="mt-3 grid gap-3 sm:grid-cols-3">
          <label className="grid gap-1 text-sm">샘플링 주파수<select name="sampleRate"><option value="">기존 설정 유지</option>{[16000, 32000, 48000].map((n) => <option key={n} value={n}>{n / 1000} kHz</option>)}</select></label>
          <label className="grid gap-1 text-sm">마이크 게인<select name="gain"><option value="">기존 설정 유지</option>{[0, 6, 12, 18, 24, 30, 36, 42].map((n) => <option key={n} value={n}>{n} dB</option>)}</select></label>
          <label className="grid gap-1 text-sm">자동 음량 조절<select name="agc"><option value="">기존 설정 유지</option><option value="on">켜기</option><option value="off">끄기</option></select></label>
        </div>
      </details>
      <div className="flex items-center gap-2">
        <Button type="submit" disabled={running || loadingPorts || !port.trim()}>{running ? "적용 중…" : "녹음기에 적용"}</Button>
        <Help label="버튼으로 USB 설정 열기">BOOT와 PWR을 2~3초 함께 눌렀다 놓으세요. USB 설정 화면이 뜨면 60초 안에 적용합니다.</Help>
      </div>
      {message && <p role="status" className="break-words text-sm">{message}</p>}
    </form>
  </CardContent></Card>;
}
